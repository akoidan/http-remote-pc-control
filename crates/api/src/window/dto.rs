use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, JsonSchema)]
#[schemars(inline)]
pub struct WindowId {
    pub wid: i64,
}

/// Rectangle bounds for a window
#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(inline)]
pub struct Bounds<T> {
    /// Left position in screen coordinates (pixels)
    pub x: T,
    /// Top position in screen coordinates (pixels)
    pub y: T,
    /// Window width in pixels
    pub width: T,
    /// Window height in pixels
    pub height: T,
}

impl From<Bounds<f64>> for native::Bounds {
    /// Cuts off fractions.
    fn from(bounds: Bounds<f64>) -> Self {
        Self { x: bounds.x as i32, y: bounds.y as i32, width: bounds.width as i32, height: bounds.height as i32 }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename = "GetWindowResponseDto")]
pub struct WindowResponse {
    /// Target window handle (HWND as number)
    pub wid: i64,
    /// Process ID of the active window
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<i64>,
    /// Absolute path to the process executable for the active window
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub bounds: Bounds<i64>,
    /// Opacity value in range 0..1 where 1 is fully opaque
    #[schemars(range(min = 0, max = 1))]
    pub opacity: f64,
    /// Window title
    pub title: String,
    /// Parent window id
    pub parent_wid: i64,
}

impl From<native::WindowInfo> for WindowResponse {
    fn from(info: native::WindowInfo) -> Self {
        let native::Bounds { x, y, width, height } = info.bounds;
        Self {
            wid: info.wid,
            pid: info.pid,
            path: info.path,
            bounds: Bounds { x: x.into(), y: y.into(), width: width.into(), height: height.into() },
            opacity: info.opacity,
            title: info.title,
            parent_wid: info.parent_wid,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum WindowAction {
    Show,
    Hide,
    Minimize,
    Restore,
    Maximize,
}

impl From<WindowAction> for native::WindowAction {
    fn from(action: WindowAction) -> Self {
        match action {
            WindowAction::Show => Self::Show,
            WindowAction::Hide => Self::Hide,
            WindowAction::Minimize => Self::Minimize,
            WindowAction::Restore => Self::Restore,
            WindowAction::Maximize => Self::Maximize,
        }
    }
}

#[derive(Debug, Deserialize, Serialize, Validate, JsonSchema)]
#[serde(deny_unknown_fields)]
#[garde(custom(not_empty))]
#[schemars(rename = "SetWindowPropertiesRequestDto")]
pub struct SetWindowPropertiesRequest {
    #[garde(skip)]
    pub bounds: Option<Bounds<f64>>,
    /// Action to apply: show | hide | minimize | restore | maximize
    #[garde(skip)]
    pub state: Option<WindowAction>,
    /// Opacity value in range 0..1 where 1 is fully opaque
    #[garde(range(min = 0.0, max = 1.0))]
    pub opacity: Option<f64>,
}

fn not_empty(body: &SetWindowPropertiesRequest, _: &()) -> garde::Result {
    if body.bounds.is_none() && body.state.is_none() && body.opacity.is_none() {
        return Err(garde::Error::new("At least one property must be provided: bounds, state, or opacity"));
    }
    Ok(())
}
