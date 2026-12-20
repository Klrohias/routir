use axum::{
    body::Body,
    http::{header, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "console-dist/"]
struct Console;

pub async fn serve(method: Method, uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path == ".gitkeep"
        || !matches!(method, Method::GET | Method::HEAD)
        || matches!(
            path.split('/').next(),
            Some("api" | "v1" | "v1beta" | "health")
        )
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let file = Console::get(path).or_else(|| {
        if path.starts_with("assets/") || path.contains('.') {
            return None;
        }
        Console::get("index.html")
    });
    let Some(file) = file else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    let headers = [
        (header::CONTENT_TYPE, file.metadata.mimetype()),
        (header::CACHE_CONTROL, cache),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    (headers, Body::from(file.data)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reserved_paths_never_return_the_spa() {
        for path in [
            "/.gitkeep",
            "/api/missing",
            "/v1/missing",
            "/health/missing",
        ] {
            let response = serve(Method::GET, Uri::from_static(path)).await;
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
        }
    }

    #[tokio::test]
    async fn deep_links_use_only_the_embedded_index() {
        let response = serve(Method::GET, Uri::from_static("/projects/example/overview")).await;
        if let Some(index) = Console::get("index.html") {
            assert_eq!(response.status(), StatusCode::OK);
            let body = axum::body::to_bytes(response.into_body(), index.data.len())
                .await
                .unwrap();
            assert_eq!(body.as_ref(), index.data.as_ref());
        } else {
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
        }
    }
}
