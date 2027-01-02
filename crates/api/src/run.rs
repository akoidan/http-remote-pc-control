use anyhow::Result;
use axum::http::StatusCode;
use native::Unsupported;
use serde::Serialize;
use serde_json::Value;
use tracing::{debug, error, info};

use crate::error::ApiError;

/// A result that's too big or too private for the log, which only gets `shown`.
pub struct Unlogged<T> {
    pub value: T,
    pub shown: String,
}

impl<T> Serialize for Unlogged<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.shown)
    }
}

/// Logs a call of a service with its result, and turns an error into a 400. `args` is a tuple or an
/// array.
pub async fn run<T: Serialize>(
    name: &str,
    args: impl Serialize,
    work: impl Future<Output = Result<T>>,
) -> Result<T, ApiError> {
    let args = to_text(&args);
    // without the brackets of the list
    let call = format!("{name}({})", args.get(1..args.len() - 1).unwrap_or_default());
    debug!("Calling {call}");
    match work.await {
        Ok(result) => {
            info!("{call} => {}", to_text(&result));
            Ok(result)
        }
        Err(e) if e.is::<Unsupported>() => Err(ApiError::new(StatusCode::BAD_REQUEST, e.to_string())),
        Err(e) => {
            error!("{call} throws {e:#}");
            Err(ApiError::new(StatusCode::BAD_REQUEST, format!("Unable to execute {name} because {e:#}")))
        }
    }
}

fn to_text(value: &impl Serialize) -> String {
    let mut value = serde_json::to_value(value).unwrap_or_default();
    remove_missing(&mut value);
    if value.is_null() { "void".to_owned() } else { value.to_string() }
}

/// Fields that weren't sent.
fn remove_missing(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.retain(|_, field| !field.is_null());
            fields.values_mut().for_each(remove_missing);
        }
        Value::Array(items) => items.iter_mut().for_each(remove_missing),
        _ => {}
    }
}
