use anyhow::Result;
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEINPUT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    SYSTEM_METRICS_INDEX, WHEEL_DELTA,
};

use super::module::Win32;
use super::{failed, send_input};
use crate::{MouseButton, MouseNative, MousePosition, ScrollDirection};

/// Positions count from the leftmost and the topmost monitor, not from the primary one.
impl MouseNative for Win32 {
    fn set_mouse_button_to_state(&self, button: MouseButton, down: bool) -> Result<()> {
        let flags = match (button, down) {
            (MouseButton::Left, true) => MOUSEEVENTF_LEFTDOWN,
            (MouseButton::Left, false) => MOUSEEVENTF_LEFTUP,
            (MouseButton::Right, true) => MOUSEEVENTF_RIGHTDOWN,
            (MouseButton::Right, false) => MOUSEEVENTF_RIGHTUP,
            (MouseButton::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
            (MouseButton::Middle, false) => MOUSEEVENTF_MIDDLEUP,
        };
        send_input(&[mouse_input(0, 0, flags)]);
        Ok(())
    }

    fn set_mouse_position(&self, position: MousePosition) -> Result<()> {
        let x = absolute(position.x, metric(SM_CXVIRTUALSCREEN));
        let y = absolute(position.y, metric(SM_CYVIRTUALSCREEN));
        send_input(&[mouse_input(x, y, MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE | MOUSEEVENTF_VIRTUALDESK)]);
        Ok(())
    }

    fn get_mouse_position(&self) -> Result<MousePosition> {
        let mut point = POINT::default();
        unsafe { GetCursorPos(&mut point) }.map_err(failed("GetCursorPos"))?;
        Ok(MousePosition {
            x: inside(point.x - metric(SM_XVIRTUALSCREEN), metric(SM_CXVIRTUALSCREEN)),
            y: inside(point.y - metric(SM_YVIRTUALSCREEN), metric(SM_CYVIRTUALSCREEN)),
        })
    }

    fn scroll(&self, direction: ScrollDirection, steps: u32) -> Result<()> {
        let (flags, delta) = match direction {
            ScrollDirection::Up => (MOUSEEVENTF_WHEEL, WHEEL_DELTA as i32),
            ScrollDirection::Down => (MOUSEEVENTF_WHEEL, -(WHEEL_DELTA as i32)),
            ScrollDirection::Right => (MOUSEEVENTF_HWHEEL, WHEEL_DELTA as i32),
            ScrollDirection::Left => (MOUSEEVENTF_HWHEEL, -(WHEEL_DELTA as i32)),
        };
        // a negative number is sent in the same 32 bits
        let mi = MOUSEINPUT { mouseData: delta as u32, dwFlags: flags, ..Default::default() };
        let step = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } };
        send_input(&vec![step; steps as usize]);
        Ok(())
    }
}

pub fn mouse_input(dx: i32, dy: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    let mi = MOUSEINPUT { dx, dy, dwFlags: flags, ..Default::default() };
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }
}

fn metric(index: SYSTEM_METRICS_INDEX) -> i32 {
    unsafe { GetSystemMetrics(index) }
}

fn inside(value: i32, size: i32) -> i32 {
    value.min(size - 1).max(0)
}

/// Pixels to 0..65535
fn absolute(value: i32, size: i32) -> i32 {
    let value = i64::from(inside(value, size)) * 65535 / i64::from((size - 1).max(1));
    value as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_outside_of_the_screen_go_to_its_edge() {
        assert_eq!([-5, 0, 960, 1919, 5000].map(|x| absolute(x, 1920)), [0, 0, 32784, 65535, 65535]);
    }
}
