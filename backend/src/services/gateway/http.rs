use crate::app::App;
use crate::error::{Result, INTERNAL};
use axum::body::{Body, Bytes};
use axum::http::{header, HeaderMap, HeaderValue};
use axum::response::Response;
use tokio::sync::mpsc;

use super::{
    routing::{prepare, Request},
    UNAVAILABLE,
};
use crate::entities::gateway::Identity;
use futures_util::StreamExt;

pub(crate) fn native_request(
    base: &str,
    protocol: &str,
    mut body: Bytes,
    headers: &mut HeaderMap,
    secret: &str,
) -> Result<(String, Bytes)> {
    let mut key = HeaderValue::from_str(secret).map_err(|_| UNAVAILABLE)?;
    key.set_sensitive(true);
    headers.remove(header::AUTHORIZATION);
    let base = base
        .strip_suffix("/v1beta")
        .or_else(|| base.strip_suffix("/v1"))
        .unwrap_or(base);
    if protocol == "messages" {
        headers.insert("x-api-key", key);
        headers
            .entry("anthropic-version")
            .or_insert(HeaderValue::from_static("2023-06-01"));
        return Ok((format!("{base}/v1/messages"), body));
    }
    headers.insert("x-goog-api-key", key);
    let mut data: serde_json::Value = serde_json::from_slice(&body).map_err(|_| UNAVAILABLE)?;
    let fields = data.as_object_mut().ok_or(UNAVAILABLE)?;
    let model = fields.remove("model").ok_or(UNAVAILABLE)?;
    let model = model.as_str().ok_or(UNAVAILABLE)?;
    let model = model.strip_prefix("models/").unwrap_or(model);
    if model.is_empty()
        || !model
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
    {
        return Err(UNAVAILABLE);
    }
    let method = if fields.remove("stream") == Some(serde_json::Value::Bool(true)) {
        "streamGenerateContent?alt=sse"
    } else {
        "generateContent"
    };
    body = data.to_string().into();
    Ok((format!("{base}/v1beta/models/{model}:{method}"), body))
}

pub(crate) async fn forward(
    app: &App,
    user: Identity,
    headers: &HeaderMap,
    raw: Bytes,
    protocol: &str,
    query: Option<&str>,
) -> Result<Response> {
    let Request {
        mut route,
        mut body,
        mut retries,
        mut meter,
        ..
    } = prepare(app, user, raw.clone(), protocol, headers, None).await?;
    let upstream = loop {
        let mut forwarded = route.headers(app, headers)?;
        if protocol == "images/edits" {
            if let Some(content_type) = headers.get(header::CONTENT_TYPE) {
                forwarded.insert(header::CONTENT_TYPE, content_type.clone());
            }
        }
        forwarded
            .entry(header::CONTENT_TYPE)
            .or_insert(HeaderValue::from_static("application/json"));
        let (url, payload) = if matches!(protocol, "gemini" | "messages") {
            native_request(
                &route.api_base,
                protocol,
                body,
                &mut forwarded,
                &app.open(&route.api_key, b"upstream")?,
            )?
        } else {
            (route.url(protocol, query), body)
        };
        let result = app
            .http
            .post(url)
            .headers(forwarded)
            .body(payload)
            .send()
            .await;
        match result {
            Ok(response) => break response,
            Err(error) => {
                if error.is_connect() && retries > 0 {
                    retries -= 1;
                    if let Ok((next, payload)) =
                        super::routing::failover(app, meter.id, raw.clone(), headers, protocol)
                            .await
                    {
                        route = next;
                        body = payload;
                        continue;
                    }
                }
                meter.finish("error").await?;
                return Err(UNAVAILABLE);
            }
        }
    };
    let status = upstream.status();
    meter.http_status = Some(i32::from(status.as_u16()));
    let mut response = Response::builder()
        .status(status)
        .header("x-routir-request-id", meter.id.to_string());
    for (name, value) in upstream.headers() {
        if matches!(
            name.as_str(),
            "content-type" | "x-request-id" | "retry-after" | "cache-control"
        ) || name.as_str().starts_with("x-ratelimit-")
        {
            response = response.header(name, value);
        }
    }
    let streaming = upstream
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/event-stream"));
    if !streaming || !status.is_success() {
        let bytes = match upstream.bytes().await {
            Ok(data) => data,
            Err(_) => {
                meter.finish("error").await?;
                return Err(UNAVAILABLE);
            }
        };
        if status.is_success() {
            if let Ok(value) = serde_json::from_slice(&bytes) {
                meter.usage.event(&value)
            } else {
                meter.finish("error").await?;
                return Err(UNAVAILABLE);
            }
        }
        meter
            .finish(if status.is_success() {
                meter.usage.terminal.unwrap_or("completed")
            } else {
                "error"
            })
            .await?;
        return response.body(Body::from(bytes)).map_err(|_| INTERNAL);
    }
    let (sender, receiver) = mpsc::channel::<std::io::Result<Bytes>>(8);
    tokio::spawn(async move {
        let mut chunks = upstream.bytes_stream();
        loop {
            let chunk = tokio::select! {chunk=chunks.next()=>chunk,_=sender.closed()=>return};
            match chunk {
                Some(Ok(data)) => {
                    meter.usage.chunk(&data);
                    if meter.progress().await.is_err() || sender.send(Ok(data)).await.is_err() {
                        return;
                    }
                }
                Some(Err(_)) => {
                    let _ = meter.finish("incomplete").await;
                    let _ = sender
                        .send(Err(std::io::Error::other("upstream disconnected")))
                        .await;
                    return;
                }
                None => break,
            }
        }
        meter.usage.chunk(b"\n");
        let _ = meter
            .finish(meter.usage.terminal.unwrap_or("incomplete"))
            .await;
    });
    let stream = futures_util::stream::unfold(receiver, |mut receiver| async move {
        receiver.recv().await.map(|item| (item, receiver))
    });
    response
        .header("x-accel-buffering", "no")
        .body(Body::from_stream(stream))
        .map_err(|_| INTERNAL)
}
