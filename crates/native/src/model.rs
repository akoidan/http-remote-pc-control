use anyhow::Result;

use crate::clipboard;
use crate::image::Image;

/// Window ids, process ids and monitor ids are `i64`, as they come from the API.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MousePosition {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScrollDirection {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowAction {
    Show,
    Hide,
    Minimize,
    Restore,
    Maximize,
}

#[derive(Clone, Debug)]
pub struct WindowInfo {
    pub wid: i64,
    pub pid: Option<i64>,
    pub path: Option<String>,
    pub bounds: Bounds,
    /// 0..1
    pub opacity: f64,
    pub title: String,
    pub parent_wid: i64,
}

#[derive(Clone, Debug)]
pub struct MonitorInfo {
    pub bounds: Bounds,
    pub work_area: Bounds,
    pub scale: f64,
    pub is_primary: bool,
}

/// In bytes.
#[derive(Clone, Debug, Default)]
pub struct ProcessMemory {
    pub working_set_size: i64,
    pub peak_working_set_size: i64,
    pub private_usage: i64,
    pub page_file_usage: i64,
}

/// In 100 nanoseconds.
#[derive(Clone, Debug, Default)]
pub struct ProcessTimes {
    /// Since 1601-01-01.
    pub creation_time: i64,
    pub kernel_time: i64,
    pub user_time: i64,
}

#[derive(Clone, Debug)]
pub struct ProcessInfo {
    pub pid: i64,
    pub parent_pid: i64,
    pub thread_count: i64,
    pub path: String,
    pub is_elevated: bool,
    pub memory: ProcessMemory,
    pub times: ProcessTimes,
}

pub trait KeyboardNative {
    fn type_string(&self, text: &str) -> Result<()>;
    fn key_tap(&self, key: &str) -> Result<()>;
    fn key_toggle(&self, key: &str, down: bool) -> Result<()>;
    fn set_keyboard_layout(&self, layout: &str) -> Result<()>;
}

pub trait MouseNative {
    fn set_mouse_button_to_state(&self, button: MouseButton, down: bool) -> Result<()>;
    fn set_mouse_position(&self, position: MousePosition) -> Result<()>;
    fn get_mouse_position(&self) -> Result<MousePosition>;
    /// Turns the wheel. One step is one notch of it.
    fn scroll(&self, direction: ScrollDirection, steps: u32) -> Result<()>;
}

pub trait WindowNative {
    /// Brings the window to the foreground.
    fn set_window_active(&self, wid: i64) -> Result<()>;
    fn get_window_active_id(&self) -> Result<i64>;
    fn get_windows_by_process_id(&self, pid: i64) -> Result<Vec<i64>>;
    fn set_window_state(&self, wid: i64, action: WindowAction) -> Result<()>;
    fn get_window_info(&self, wid: i64) -> Result<WindowInfo>;
    fn set_window_bounds(&self, wid: i64, bounds: Bounds) -> Result<()>;
    /// 0..1
    fn set_window_opacity(&self, wid: i64, opacity: f64) -> Result<()>;
}

pub trait MonitorNative {
    fn get_monitors(&self) -> Result<Vec<i64>>;
    fn get_monitor_info(&self, mid: i64) -> Result<MonitorInfo>;
    fn get_main_monitor(&self) -> Result<i64>;
}

pub trait ScreenNative {
    /// One pixel of the image is one pixel of the mouse position. `area` is inside of a monitor.
    fn capture_screen(&self, area: Bounds) -> Result<Image>;
    /// As big as the bounds of the window.
    fn capture_window(&self, wid: i64) -> Result<Image>;
}

/// The same library works everywhere.
pub trait ClipboardNative {
    /// Empty if there's no text.
    fn get_clipboard(&self) -> Result<String> {
        clipboard::get()
    }

    fn set_clipboard(&self, text: &str) -> Result<()> {
        clipboard::set(text)
    }
}

pub trait ProcessNative {
    fn get_process_info(&self, pid: i64) -> Result<ProcessInfo>;
}

pub trait NativeModule:
    KeyboardNative + MouseNative + WindowNative + MonitorNative + ProcessNative + ScreenNative + ClipboardNative
{
}

impl<T> NativeModule for T where
    T: KeyboardNative + MouseNative + WindowNative + MonitorNative + ProcessNative + ScreenNative + ClipboardNative
{
}

/// This operating system can't do it.
#[derive(Debug)]
pub struct Unsupported(pub &'static str);

impl std::fmt::Display for Unsupported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Unsupported method {} on platform {}", self.0, std::env::consts::OS)
    }
}

impl std::error::Error for Unsupported {}
