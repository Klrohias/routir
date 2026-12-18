use crate::app::App;
use crate::error::{bad, Result, INTERNAL};
use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket};
use axum::http::HeaderMap;
use serde_json::Value as Data;
use std::time::Duration;
use tokio::time::timeout;
use uuid::Uuid;

use super::{
    identity,
    routing::{prepare, Request},
    IDLE, UNAVAILABLE,
};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, Message as Frame},
};
pub(crate) async fn session(
    client: &mut WebSocket,
    app: &App,
    headers: &HeaderMap,
    query: Option<&str>,
    peer: std::net::SocketAddr,
) -> Result<()> {
    let mut server: Option<
        tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
    > = None;
    let mut sticky: Option<(Uuid, String)> = None;
    loop {
        let raw = match timeout(IDLE, client.recv())
            .await
            .map_err(|_| UNAVAILABLE)?
        {
            Some(Ok(Message::Text(text))) => Bytes::from(text),
            Some(Ok(Message::Binary(bytes))) => Bytes::from(bytes),
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
            _ => {
                if let Some(socket) = server.as_mut() {
                    let _ = socket.close(None).await;
                }
                return Ok(());
            }
        };
        let Request {
            route,
            body,
            mut meter,
            model,
            ..
        } = prepare(
            app,
            identity(app, headers, peer).await?,
            raw,
            "responses.ws",
            headers,
            sticky.as_ref().map(|(id, model)| (*id, model.as_str())),
        )
        .await?;
        if server.is_none() {
            let url = route.url("responses", query).replacen("http", "ws", 1);
            let mut request = url.into_client_request().map_err(|_| UNAVAILABLE)?;
            request.headers_mut().extend(route.headers(app, headers)?);
            let Ok(Ok((socket, _))) =
                timeout(Duration::from_secs(15), connect_async(request)).await
            else {
                meter.finish("error").await?;
                return Err(UNAVAILABLE);
            };
            server = Some(socket);
        }
        sticky = Some((route.id, model));
        let upstream = server.as_mut().ok_or(UNAVAILABLE)?;
        if upstream
            .send(Frame::Text(
                String::from_utf8(body.to_vec()).map_err(|_| INTERNAL)?,
            ))
            .await
            .is_err()
        {
            meter.finish("error").await?;
            return Err(UNAVAILABLE);
        }
        loop {
            tokio::select! {
                incoming=client.recv()=>match incoming {
                    Some(Ok(Message::Ping(_)|Message::Pong(_)))=>continue,
                    Some(Ok(Message::Text(text))) if serde_json::from_str::<Data>(&text).is_ok_and(|event|event["type"]=="response.cancel")=>upstream.send(Frame::Text(text)).await.map_err(|_|UNAVAILABLE)?,
                    Some(Ok(Message::Text(_)|Message::Binary(_)))=>return Err(bad("请等待当前响应完成")),
                    _=>{
                        let _=upstream.close(None).await;
                        return Ok(())
                    }
                },
                outgoing=timeout(IDLE,upstream.next())=>{
                    let frame=match outgoing {
                        Ok(Some(Ok(Frame::Text(text))))=>Message::Text(text),
                        Ok(Some(Ok(Frame::Binary(bytes))))=>Message::Binary(bytes),
                        Ok(Some(Ok(Frame::Ping(_)|Frame::Pong(_))))=>continue,
                        _=>{meter.finish("incomplete").await?;return Err(UNAVAILABLE)}
                    };
                    if let Ok(event)=serde_json::from_slice(frame.to_text().unwrap_or_default().as_bytes()){meter.usage.event(&event)}
                    if let Some(status)=meter.usage.terminal {meter.finish(status).await?;}else{meter.progress().await?;}
                    client.send(frame).await.map_err(|_|UNAVAILABLE)?;
                    if meter.settled {break}
                }
            }
        }
    }
}
