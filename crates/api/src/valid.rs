use aide::OperationInput;
use aide::generate::GenContext;
use aide::openapi::Operation;
use axum::Json;
use axum::body::Bytes;
use axum::extract::{FromRequest, FromRequestParts, Path, Query, Request};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, header};
use garde::Validate;
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde_json::{Number, Value};

use crate::error::ApiError;

/// A checked JSON body: `serde` checks the types, `garde` the limits. Wrong input is a 400 with a list of mistakes.
pub struct Valid<T>(pub T);

/// The same for `?name=value`.
pub struct ValidQuery<T>(pub T);

/// Numbers in the path.
pub struct PathId<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned + Validate<Context = ()>> FromRequest<S> for Valid<T> {
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, ApiError> {
        let is_json = is_json(request.headers());
        let body = Bytes::from_request(request, state).await.map_err(|e| bad_request(e.to_string()))?;
        if !is_json {
            return Err(mistakes([": Expected a body with content-type application/json".to_owned()]));
        }
        let mut body: Value = if body.is_empty() {
            Value::Object(serde_json::Map::new())
        } else {
            serde_json::from_slice(&body).map_err(|e| bad_request(e.to_string()))?
        };
        if !body.is_object() {
            return Err(mistakes([": Expected an object".to_owned()]));
        }
        check_values(&mut body, "")?;
        let body: T = serde_path_to_error::deserialize(body).map_err(|e| {
            mistakes([format!(
                "{}: {}",
                Some(e.path().to_string()).filter(|p| p != ".").unwrap_or_default(),
                e.inner()
            )])
        })?;
        check_limits(&body)?;
        Ok(Self(body))
    }
}

impl<S: Send + Sync, T: DeserializeOwned + Validate<Context = ()>> FromRequestParts<S> for ValidQuery<T> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, ApiError> {
        let Query(query) = Query::<T>::try_from_uri(&parts.uri).map_err(|e| mistakes([e.body_text()]))?;
        check_limits(&query)?;
        Ok(Self(query))
    }
}

impl<S: Send + Sync, T: DeserializeOwned + Send> FromRequestParts<S> for PathId<T> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let path = Path::from_request_parts(parts, state).await;
        path.map(|Path(id)| Self(id)).map_err(|_| bad_request("Validation failed (numeric string is expected)"))
    }
}

fn is_json(headers: &HeaderMap) -> bool {
    let content_type = headers.get(header::CONTENT_TYPE).and_then(|value| value.to_str().ok()).unwrap_or_default();
    content_type.split(';').next().unwrap_or_default().trim().eq_ignore_ascii_case("application/json")
}

/// `null` isn't the same as a missing field, and `5.0` is the same as `5`, unlike in `serde`.
fn check_values(value: &mut Value, path: &str) -> Result<(), ApiError> {
    let inner = |name: &str| if path.is_empty() { name.to_owned() } else { format!("{path}.{name}") };
    match value {
        Value::Null => return Err(mistakes([format!("{path}: Expected a value, received null")])),
        Value::Number(number) => *number = without_zero_fraction(number),
        Value::Array(items) => {
            for (i, item) in items.iter_mut().enumerate() {
                check_values(item, &inner(&i.to_string()))?;
            }
        }
        Value::Object(fields) => {
            for (name, field) in fields {
                check_values(field, &inner(name))?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub fn without_zero_fraction(number: &Number) -> Number {
    match number.as_f64() {
        Some(float) if number.is_f64() && float.fract() == 0.0 && float.abs() < 9e15 => (float as i64).into(),
        _ => number.clone(),
    }
}

fn check_limits(value: &impl Validate<Context = ()>) -> Result<(), ApiError> {
    let text = |(path, error): &(garde::Path, garde::Error)| format!("{}: {error}", camel_case(&path.to_string()));
    value.validate().map_err(|report| mistakes(report.iter().map(text)))
}

/// `garde` knows only the names in Rust, clients know the ones in JSON.
fn camel_case(name: &str) -> String {
    let mut upper = false;
    let characters = name.chars().filter_map(|c| match c {
        '_' => {
            upper = true;
            None
        }
        c if std::mem::take(&mut upper) => Some(c.to_ascii_uppercase()),
        c => Some(c),
    });
    characters.collect()
}

fn mistakes(mistakes: impl IntoIterator<Item = String>) -> ApiError {
    bad_request(mistakes.into_iter().collect::<Vec<_>>())
}

fn bad_request(message: impl Into<Value>) -> ApiError {
    ApiError::new(StatusCode::BAD_REQUEST, message)
}

impl<T: JsonSchema> OperationInput for Valid<T> {
    fn operation_input(ctx: &mut GenContext, operation: &mut Operation) {
        Json::<T>::operation_input(ctx, operation);
    }
}

impl<T: JsonSchema> OperationInput for ValidQuery<T> {
    fn operation_input(ctx: &mut GenContext, operation: &mut Operation) {
        Query::<T>::operation_input(ctx, operation);
    }
}

impl<T: JsonSchema> OperationInput for PathId<T> {
    fn operation_input(ctx: &mut GenContext, operation: &mut Operation) {
        Path::<T>::operation_input(ctx, operation);
    }
}
