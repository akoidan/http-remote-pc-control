use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

/// `{"message": ..., "error": "Bad Request", "statusCode": 400}`
#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    /// A list for wrong input, otherwise a text.
    pub message: Value,
}

impl ApiError {
    pub fn new(status: StatusCode, message: impl Into<Value>) -> Self {
        Self { status, message: message.into() }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let error = self.status.canonical_reason().unwrap_or_default();
        let body = json!({"message": self.message, "error": error, "statusCode": self.status.as_u16()});
        (self.status, Json(body)).into_response()
    }
}

/// Errors aren't in the OpenAPI file.
impl aide::OperationOutput for ApiError {
    type Inner = Self;
}
