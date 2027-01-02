use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, Serializer};

// Used both ways: where to move the mouse, and where it is.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, Validate, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "MousePositionRRDto")]
pub struct MousePositionRR {
    /// X coordinate to move mouse to
    #[garde(skip)]
    #[serde(serialize_with = "without_zero_fraction")]
    pub x: f64,
    /// Y coordinate to move mouse to
    #[garde(skip)]
    #[serde(serialize_with = "without_zero_fraction")]
    pub y: f64,
}

/// `5` instead of `5.0`, some clients only read whole numbers.
fn without_zero_fraction<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    if value.fract() == 0.0 { serializer.serialize_i64(*value as i64) } else { serializer.serialize_f64(*value) }
}

/// Request to move mouse with human-like movement. The movement follows a natural curved path with smooth acceleration and deceleration. The path includes subtle variations to mimic human motor control, with configurable curve intensity and movement variance.
#[derive(Debug, Deserialize, Serialize, Validate, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(rename = "MouseMoveHumanRequestDto")]
pub struct MouseMoveHumanRequest {
    /// Maximum random offset in pixels from the target X coordinate. Adds natural imprecision to final position.
    #[garde(skip)]
    #[serde(default)]
    pub destination_random_x: u32,
    /// Maximum random offset in pixels from the target Y coordinate. Adds natural imprecision to final position.
    #[garde(skip)]
    #[serde(default)]
    pub destination_random_y: u32,
    /// Base delay between movements in milliseconds. Actual delay will vary randomly between 80% and 120% of this value.
    #[garde(range(min = 1, max = 999))]
    #[serde(default = "default_delay")]
    pub delay_between_iterations: u32,
    /// Approximate number of pixels between movement updates. Lower values make movement smoother but slower.
    #[garde(range(min = 5, max = 200))]
    #[serde(default = "default_pixels")]
    pub pixels_per_iteration: u32,
    /// Base intensity of the curve. 0.1 is nearly straight, 1.0 allows for significant curves.
    #[garde(range(min = 0.1, max = 1.0))]
    #[serde(default = "default_curve")]
    pub curve_intensity: f64,
    /// Amount of random variation in curve intensity. 0 = no variation, 0.5 = ±50% variation
    #[garde(range(min = 0.0, max = 0.5))]
    #[serde(default = "default_curve_deviation")]
    pub curve_intensity_deviation: f64,
    /// X coordinate to move mouse to
    #[garde(skip)]
    pub x: f64,
    /// Y coordinate to move mouse to
    #[garde(skip)]
    pub y: f64,
}

fn default_delay() -> u32 {
    5
}

fn default_pixels() -> u32 {
    50
}

fn default_curve() -> f64 {
    0.3
}

fn default_curve_deviation() -> f64 {
    0.2
}

/// Mouse button
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
#[schemars(inline)]
pub enum MouseButton {
    #[default]
    Left,
    Right,
    Middle,
}

impl From<MouseButton> for native::MouseButton {
    fn from(button: MouseButton) -> Self {
        match button {
            MouseButton::Left => Self::Left,
            MouseButton::Right => Self::Right,
            MouseButton::Middle => Self::Middle,
        }
    }
}

/// Request to perform a mouse button click
#[derive(Debug, Deserialize, Serialize, Validate, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "MouseClickRequestDto")]
pub struct MouseClickRequest {
    #[garde(skip)]
    #[serde(default)]
    pub button: MouseButton,
}

/// Where the page goes. Not every program can scroll to the left and right
#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "UPPERCASE")]
#[schemars(inline)]
pub enum ScrollDirection {
    Up,
    Down,
    Left,
    Right,
}

impl From<ScrollDirection> for native::ScrollDirection {
    fn from(direction: ScrollDirection) -> Self {
        match direction {
            ScrollDirection::Up => Self::Up,
            ScrollDirection::Down => Self::Down,
            ScrollDirection::Left => Self::Left,
            ScrollDirection::Right => Self::Right,
        }
    }
}

/// Request to turn the mouse wheel
#[derive(Debug, Deserialize, Serialize, Validate, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "MouseScrollRequestDto")]
pub struct MouseScrollRequest {
    #[garde(skip)]
    pub direction: ScrollDirection,
    /// Notches of the wheel, usually 3 lines each
    #[garde(range(min = 1, max = 100))]
    #[serde(default = "default_steps")]
    pub steps: u32,
}

fn default_steps() -> u32 {
    1
}
