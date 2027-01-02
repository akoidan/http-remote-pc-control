use std::thread::sleep;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{CGEvent, CGEventField, CGEventFlags, CGEventType, CGMouseButton, CGScrollEventUnit};

use super::keyboard::post;
use super::module::Mac;
use super::monitor::display_bounds;
use crate::{Bounds, MouseButton, MouseNative, MousePosition, ScrollDirection};

/// As many as on Windows.
const LINES_PER_STEP: i32 = 3;

/// The default of macOS.
const DOUBLE_CLICK: Duration = Duration::from_millis(500);

#[derive(Clone, Copy)]
pub struct Click {
    button: MouseButton,
    position: MousePosition,
    time: Instant,
    /// 2 for a double click.
    count: i64,
}

impl MouseNative for Mac {
    fn set_mouse_button_to_state(&self, button: MouseButton, down: bool) -> Result<()> {
        let position = self.get_mouse_position()?;
        if down {
            let now = Click { button, position, time: Instant::now(), count: 1 };
            let count = self.last_click.get().map_or(1, |last| next_count(&last, &now));
            self.last_click.set(Some(Click { count, ..now }));
        }
        let kind = match (button, down) {
            (MouseButton::Left, true) => CGEventType::LeftMouseDown,
            (MouseButton::Left, false) => CGEventType::LeftMouseUp,
            (MouseButton::Right, true) => CGEventType::RightMouseDown,
            (MouseButton::Right, false) => CGEventType::RightMouseUp,
            (MouseButton::Middle, true) => CGEventType::OtherMouseDown,
            (MouseButton::Middle, false) => CGEventType::OtherMouseUp,
        };
        self.held_button.set(down.then_some(button));
        self.mouse_event(kind, position, button)
    }

    fn set_mouse_position(&self, position: MousePosition) -> Result<()> {
        let position = nearest(position, &display_bounds()?);
        let button = self.held_button.get();
        let kind = match button {
            None => CGEventType::MouseMoved,
            Some(MouseButton::Left) => CGEventType::LeftMouseDragged,
            Some(MouseButton::Right) => CGEventType::RightMouseDragged,
            Some(MouseButton::Middle) => CGEventType::OtherMouseDragged,
        };
        self.mouse_event(kind, position, button.unwrap_or(MouseButton::Left))?;
        // the mouse moves a few milliseconds later, and a click would still be at the old place
        for _ in 0..50 {
            if self.get_mouse_position()? == position {
                break;
            }
            sleep(Duration::from_millis(1));
        }
        Ok(())
    }

    fn get_mouse_position(&self) -> Result<MousePosition> {
        let event = CGEvent::new(None).context("Unable to get the mouse position")?;
        let CGPoint { x, y } = CGEvent::location(Some(&event));
        Ok(MousePosition { x: x.floor() as i32, y: y.floor() as i32 })
    }

    fn scroll(&self, direction: ScrollDirection, steps: u32) -> Result<()> {
        let (vertical, horizontal) = match direction {
            ScrollDirection::Up => (LINES_PER_STEP, 0),
            ScrollDirection::Down => (-LINES_PER_STEP, 0),
            ScrollDirection::Left => (0, LINES_PER_STEP),
            ScrollDirection::Right => (0, -LINES_PER_STEP),
        };
        for _ in 0..steps {
            let lines = CGScrollEventUnit::Line;
            let event = CGEvent::new_scroll_wheel_event2(Some(&self.source), lines, 2, vertical, horizontal, 0);
            let event = event.context("Unable to create a scroll event")?;
            CGEvent::set_flags(Some(&event), CGEventFlags::from_bits_retain(self.held_modifiers.get()));
            post(&event);
        }
        Ok(())
    }
}

impl Mac {
    fn mouse_event(&self, kind: CGEventType, position: MousePosition, button: MouseButton) -> Result<()> {
        let point = CGPoint { x: position.x.into(), y: position.y.into() };
        let number = match button {
            MouseButton::Left => CGMouseButton::Left,
            MouseButton::Right => CGMouseButton::Right,
            MouseButton::Middle => CGMouseButton::Center,
        };
        let event = CGEvent::new_mouse_event(Some(&self.source), kind, point, number);
        let event = event.context("Unable to create a mouse event")?;
        if kind != CGEventType::MouseMoved {
            let count = self.last_click.get().map_or(1, |click| click.count);
            CGEvent::set_integer_value_field(Some(&event), CGEventField::MouseEventClickState, count);
        }
        CGEvent::set_flags(Some(&event), CGEventFlags::from_bits_retain(self.held_modifiers.get()));
        post(&event);
        Ok(())
    }
}

fn next_count(last: &Click, now: &Click) -> i64 {
    let near = (last.position.x - now.position.x).abs() <= 4 && (last.position.y - now.position.y).abs() <= 4;
    if near && last.button == now.button && now.time - last.time < DOUBLE_CLICK { last.count + 1 } else { 1 }
}

/// macOS lets the mouse leave the screen.
fn nearest(position: MousePosition, displays: &[Bounds]) -> MousePosition {
    let inside =
        displays.iter().filter(|display| display.width > 0 && display.height > 0).map(|display| MousePosition {
            x: position.x.clamp(display.x, display.x + display.width - 1),
            y: position.y.clamp(display.y, display.y + display.height - 1),
        });
    let distance = |to: &MousePosition| {
        let [x, y] = [to.x.abs_diff(position.x), to.y.abs_diff(position.y)].map(f64::from);
        x.hypot(y)
    };
    inside.min_by(|a, b| distance(a).total_cmp(&distance(b))).unwrap_or(position)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mouse_stays_on_the_displays() {
        let displays = [(0, 0, 2048, 1280), (-1000, 100, 1000, 500)];
        let displays = displays.map(|(x, y, width, height)| Bounds { x, y, width, height });
        let at = |x, y| nearest(MousePosition { x, y }, &displays);
        assert_eq!(at(5, 7), MousePosition { x: 5, y: 7 });
        assert_eq!(at(-500, 200), MousePosition { x: -500, y: 200 });
        assert_eq!(at(99999, -3), MousePosition { x: 2047, y: 0 });
        assert_eq!(at(-900, 9), MousePosition { x: -900, y: 100 });
    }

    #[test]
    fn fast_clicks_are_double_clicks() {
        let first = Click {
            button: MouseButton::Left,
            position: MousePosition { x: 10, y: 10 },
            time: Instant::now(),
            count: 1,
        };
        let later = |milliseconds| Click { time: first.time + Duration::from_millis(milliseconds), ..first };
        assert_eq!(next_count(&first, &later(100)), 2);
        assert_eq!(next_count(&first, &later(600)), 1);
        assert_eq!(next_count(&first, &Click { button: MouseButton::Right, ..later(100) }), 1);
        assert_eq!(next_count(&first, &Click { position: MousePosition { x: 20, y: 10 }, ..later(100) }), 1);
    }
}
