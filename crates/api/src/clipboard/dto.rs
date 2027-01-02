use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Validate, JsonSchema)]
#[garde(allow_unvalidated)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "ClipboardTextDto")]
pub struct ClipboardText {
    /// Empty if nothing is copied, or if it isn't a text
    pub text: String,
}
