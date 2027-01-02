use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, Validate, JsonSchema)]
#[schemars(inline)]
pub struct ScreenshotQuery {
    /// Id of a monitor. Without it and `wid` it's the main one
    #[garde(skip)]
    pub mid: Option<i64>,
    /// Id of a window, instead of a monitor
    #[garde(skip)]
    pub wid: Option<i64>,
    /// Left side of the area, counted from the left side of the monitor or window. Default 0
    #[garde(range(min = 0))]
    pub x: Option<i32>,
    /// Top of the area, counted from the top of the monitor or window. Default 0
    #[garde(range(min = 0))]
    pub y: Option<i32>,
    /// Width of the area. By default everything to the right side
    #[garde(range(min = 1))]
    pub width: Option<i32>,
    /// Height of the area. By default everything to the bottom
    #[garde(range(min = 1))]
    pub height: Option<i32>,
}
