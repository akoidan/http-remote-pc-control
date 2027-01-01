use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize, Validate, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schemars(rename = "ConnectRequestDto")]
pub struct ConnectRequest {
    /// Name of the PC that wants to control this one. Its public key is saved with this name
    #[garde(pattern(r"^[A-Za-z0-9_-]{1,64}$"))]
    pub name: String,
}

/// What is needed to pair
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename = "ConnectResponseDto")]
pub struct ConnectResponse {
    /// This PC shows 6 digits now. Call /connect/password before /connect/accept
    pub one_time_password: bool,
}

/// One message of SPAKE2, both sides send one
#[derive(Debug, Deserialize, Serialize, Validate, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schemars(rename = "PasswordMessageDto")]
pub struct PasswordMessage {
    /// Bytes as hex
    #[garde(length(min = 2, max = 200))]
    pub message: String,
}

#[derive(Debug, Deserialize, Serialize, Validate, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schemars(rename = "AcceptRequestDto")]
pub struct AcceptRequest {
    /// Proof that the client knows the one-time password, as hex. Only if it's needed
    #[garde(inner(length(min = 2, max = 200)))]
    pub proof: Option<String>,
}

/// This PC trusts the client now
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename = "AcceptResponseDto")]
pub struct AcceptResponse {
    /// ID of this PC
    pub id: String,
    /// Permanent public key of this PC in the PEM format. The client should save it and refuse all others
    pub public_key: String,
    /// Proof that this PC knows the one-time password, as hex. Only if it was needed
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proof: Option<String>,
}
