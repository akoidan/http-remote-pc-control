use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize, Validate, JsonSchema)]
#[garde(allow_unvalidated)]
#[schemars(inline)]
pub struct UploadFilesQuery {
    /// Replaces files that already exist. Without it they are an error
    #[serde(default)]
    pub overwrite: bool,
}

// Only describes the body, the files are saved while they arrive.
/// Files to save
#[derive(JsonSchema)]
#[schemars(rename = "UploadFilesRequestDto")]
#[expect(dead_code)]
pub struct UploadFilesRequest {
    /// One or more files. The file name of each part is a full path on this PC, e.g. C:/games/maps/a.txt or /home/me/maps/a.txt. Any other path, e.g. maps/a.txt, is inside of the Downloads folder. Missing folders are created. A path that ends with / only creates the folder. The names of the parts don't matter
    #[schemars(extend("items" = {"type": "string", "format": "binary"}), length(min = 1))]
    pub files: Vec<String>,
}

/// Optional headers of each part
#[derive(Clone, Debug, Default, Deserialize, Validate, JsonSchema)]
pub struct UploadFileHeaders {
    /// Permissions like in chmod, e.g. 755. Only for Linux and macOS
    #[garde(pattern(r"^[0-7]{3,4}$"))]
    #[serde(rename = "x-file-mode")]
    pub mode: Option<String>,
    /// Name of the user who will own the file and the folders created for it. By default it's the user who runs this app. On Linux and macOS only root can choose another one
    #[garde(length(min = 1))]
    #[serde(rename = "x-file-user")]
    pub user: Option<String>,
}

/// Saved file or created folder
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "UploadedFileDto")]
pub struct UploadedFile {
    /// Full path on this PC
    pub path: String,
    /// Size in bytes
    pub size: i64,
}
