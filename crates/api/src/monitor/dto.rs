use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, JsonSchema)]
#[schemars(inline)]
pub struct MonitorId {
    pub mid: i64,
}

/// Monitor rectangle bounds
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(inline)]
pub struct MonitorBounds {
    /// Left position in screen coordinates (pixels)
    pub x: i64,
    /// Top position in screen coordinates (pixels)
    pub y: i64,
    /// Monitor width in pixels
    pub width: i64,
    /// Monitor height in pixels
    pub height: i64,
}

impl From<native::Bounds> for MonitorBounds {
    fn from(bounds: native::Bounds) -> Self {
        Self { x: bounds.x.into(), y: bounds.y.into(), width: bounds.width.into(), height: bounds.height.into() }
    }
}

/// Monitor information
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename = "MonitorInfoResponseDto")]
pub struct MonitorInfoResponse {
    /// Full monitor bounds
    pub bounds: MonitorBounds,
    /// Usable desktop area excluding taskbar/docks
    pub work_area: MonitorBounds,
    /// Monitor scale factor
    pub scale: f64,
    /// True if this is the primary display
    pub is_primary: bool,
}

impl From<native::MonitorInfo> for MonitorInfoResponse {
    fn from(info: native::MonitorInfo) -> Self {
        Self {
            bounds: info.bounds.into(),
            work_area: info.work_area.into(),
            scale: info.scale,
            is_primary: info.is_primary,
        }
    }
}
