use anyhow::Result;
use x11rb::protocol::xproto::{BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConnectionExt as _, MOTION_NOTIFY_EVENT};
use x11rb::protocol::xtest::ConnectionExt as _;

use super::module::Linux;
use crate::{MouseButton, MouseNative, MousePosition, ScrollDirection};

impl MouseNative for Linux {
    fn set_mouse_button_to_state(&self, button: MouseButton, down: bool) -> Result<()> {
        let event = if down { BUTTON_PRESS_EVENT } else { BUTTON_RELEASE_EVENT };
        let button = match button {
            MouseButton::Left => 1,
            MouseButton::Middle => 2,
            MouseButton::Right => 3,
        };
        Ok(self.connection.xtest_fake_input(event, button, x11rb::CURRENT_TIME, x11rb::NONE, 0, 0, 0)?.check()?)
    }

    fn set_mouse_position(&self, position: MousePosition) -> Result<()> {
        let [x, y] = [position.x, position.y].map(coordinate);
        let motion =
            self.connection.xtest_fake_input(MOTION_NOTIFY_EVENT, 0, x11rb::CURRENT_TIME, x11rb::NONE, x, y, 0);
        Ok(motion?.check()?)
    }

    fn get_mouse_position(&self) -> Result<MousePosition> {
        let pointer = self.connection.query_pointer(self.root())?.reply()?;
        Ok(MousePosition { x: pointer.root_x.into(), y: pointer.root_y.into() })
    }

    /// X11 has buttons for the wheel.
    fn scroll(&self, direction: ScrollDirection, steps: u32) -> Result<()> {
        let button = match direction {
            ScrollDirection::Up => 4,
            ScrollDirection::Down => 5,
            ScrollDirection::Left => 6,
            ScrollDirection::Right => 7,
        };
        for _ in 0..steps {
            for event in [BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT] {
                let event = self.connection.xtest_fake_input(event, button, x11rb::CURRENT_TIME, x11rb::NONE, 0, 0, 0);
                event?.check()?;
            }
        }
        Ok(())
    }
}

/// X11 only has 16 bits for them.
pub fn coordinate(value: i32) -> i16 {
    value.clamp(i16::MIN.into(), i16::MAX.into()) as i16
}
