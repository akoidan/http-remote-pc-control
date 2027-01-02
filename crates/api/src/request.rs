use std::sync::Arc;

use axum::Router;
use axum::body::{Body, Bytes, to_bytes};
use axum::extract::Request;
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::middleware::{Next, from_fn};
use axum::response::{IntoResponse, Response};
use tracing::{debug, error};

use crate::error::ApiError;

/// For everything except files. Enough for long texts in the clipboard.
const MAX_BODY: usize = 2 * 1024 * 1024;
/// Characters of a body.
const LONGEST_LOG: usize = 2000;

tokio::task_local! {
    pub(crate) static REQUEST_ID: Arc<str>;
}

/// Every log line of `future` shows this id.
pub async fn with_request_id<F: Future>(id: Arc<str>, future: F) -> F::Output {
    REQUEST_ID.scope(id, future).await
}

pub fn request_id() -> Option<Arc<str>> {
    REQUEST_ID.try_with(Arc::clone).ok()
}

/// Gives every request an id and logs it, also the ones to unknown paths.
pub fn with_logs(router: Router) -> Router {
    let router = router.fallback(not_found).method_not_allowed_fallback(not_found);
    // inside of another router, so the path can still be changed here
    Router::new().fallback_service(router).layer(from_fn(handle))
}

async fn not_found(method: Method, uri: Uri) -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, format!("Cannot {method} {uri}"))
}

async fn handle(request: Request, next: Next) -> Response {
    let id = request.headers().get("x-request-id").and_then(|id| id.to_str().ok()).map_or_else(random_id, Into::into);
    let (mut parts, body) = request.into_parts();
    // files go to the disk while they arrive
    let (body, body_text) = if is_multipart(&parts.headers) {
        (body, "<files>".to_owned())
    } else {
        let Ok(body) = to_bytes(body, MAX_BODY).await else {
            return ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "request entity too large").into_response();
        };
        let body_text = shown(parts.uri.path(), &body);
        (Body::from(body), body_text)
    };
    let call = async move {
        let name = format!("{} {}", parts.method, parts.uri);
        debug!("<<== {name} {body_text}");
        parts.uri = without_last_slash(parts.uri);
        let path = parts.uri.path().to_owned();
        let (parts, body) = next.run(Request::from_parts(parts, body)).await.into_parts();
        // files and images are sent while they are read
        if !is_text(&parts.headers) {
            debug!("==>> {name}: <file>");
            return Response::from_parts(parts, body);
        }
        let body = to_bytes(body, usize::MAX).await.unwrap_or_default();
        debug!("==>> {name}: {}", shown(&path, &body));
        Response::from_parts(parts, Body::from(body))
    };
    // In its own task: it has to finish even if the client is gone, otherwise a held key would stay pressed.
    match tokio::spawn(with_request_id(id, call)).await {
        Ok(response) => response,
        Err(e) => {
            error!("Request crashed: {e}");
            ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, "Internal server error").into_response()
        }
    }
}

fn is_multipart(headers: &HeaderMap) -> bool {
    let content_type = headers.get(CONTENT_TYPE).and_then(|value| value.to_str().ok()).unwrap_or_default();
    content_type.trim_start().to_ascii_lowercase().starts_with("multipart/form-data")
}

/// Answers without a body don't have a type.
fn is_text(headers: &HeaderMap) -> bool {
    let Some(content_type) = headers.get(CONTENT_TYPE) else { return true };
    [&b"application/json"[..], b"text/"].iter().any(|text| content_type.as_bytes().starts_with(text))
}

/// For the log. People copy their passwords, so the clipboard isn't shown.
fn shown(path: &str, body: &Bytes) -> String {
    if path.starts_with("/clipboard") {
        return format!("<{} bytes>", body.len());
    }
    let text = String::from_utf8_lossy(body);
    match text.char_indices().nth(LONGEST_LOG) {
        Some((end, _)) => format!("{}... <{} bytes>", &text[..end], body.len()),
        None => text.into_owned(),
    }
}

fn random_id() -> Arc<str> {
    let character = || char::from_digit(rand::random_range(0..36), 36).unwrap_or_default();
    std::iter::repeat_with(character).take(4).collect::<String>().into()
}

/// `/app/ping/` works like `/app/ping`.
fn without_last_slash(uri: Uri) -> Uri {
    let path = uri.path();
    let Some(shorter) = path.strip_suffix('/').filter(|path| !path.is_empty()) else { return uri };
    let query = uri.query().map(|query| format!("?{query}")).unwrap_or_default();
    format!("{shorter}{query}").parse().unwrap_or(uri)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use axum::routing::get;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    use super::*;

    async fn send(router: Router, method: Method, uri: &str) -> (StatusCode, Value) {
        let request = Request::builder().method(method).uri(uri).header("x-request-id", "abc").body(Body::empty());
        let response = router.oneshot(request.unwrap()).await.unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
    }

    #[tokio::test]
    async fn handlers_know_the_request_id() {
        let ids = Router::new().route("/id", get(|| async { json!(request_id().as_deref()).to_string() }));
        assert_eq!(send(with_logs(ids.clone()), Method::GET, "/id/?a=1").await, (StatusCode::OK, json!("abc")));
        let request = Request::builder().uri("/id").body(Body::empty()).unwrap();
        let body = with_logs(ids).oneshot(request).await.unwrap().into_body();
        assert_eq!(to_bytes(body, 100).await.unwrap().len(), "\"k3fa\"".len());
    }

    #[tokio::test]
    async fn unknown_paths_and_methods_are_not_found() {
        let router = || with_logs(Router::new().route("/id", get(|| async {})));
        for (method, uri) in [(Method::GET, "/nope?a=1"), (Method::POST, "/id"), (Method::GET, "/")] {
            let message = format!("Cannot {method} {uri}");
            let expected = json!({"message": message, "error": "Not Found", "statusCode": 404});
            assert_eq!(send(router(), method, uri).await, (StatusCode::NOT_FOUND, expected));
        }
    }

    #[tokio::test]
    async fn a_request_finishes_even_if_the_client_is_gone() {
        let finished = Arc::new(Mutex::new(false));
        let result = finished.clone();
        let slow = || async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            *result.lock().unwrap() = true;
        };
        let request = send(with_logs(Router::new().route("/slow", get(slow))), Method::GET, "/slow");
        assert!(tokio::time::timeout(Duration::from_millis(10), request).await.is_err());
        assert!(!*finished.lock().unwrap());
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(*finished.lock().unwrap());
    }

    #[tokio::test]
    async fn a_crash_is_an_internal_error() {
        async fn crash() {
            panic!("test")
        }
        let (status, body) = send(with_logs(Router::new().route("/crash", get(crash))), Method::GET, "/crash").await;
        assert_eq!((status, &body["statusCode"]), (StatusCode::INTERNAL_SERVER_ERROR, &json!(500)));
    }
}
