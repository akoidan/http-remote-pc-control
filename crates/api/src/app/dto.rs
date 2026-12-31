use schemars::JsonSchema;
use serde::Serialize;

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum Status {
    Ok,
}

/// Ping response
#[derive(Serialize, JsonSchema)]
#[schemars(rename = "PingResponseDto")]
pub struct PingResponse {
    /// Ping status
    pub status: Status,
    /// Application version
    pub version: String,
}
