use std::thread::sleep;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowAlpha,
    kCGWindowBounds, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerPID,
};

use super::accessibility::Element;
use super::module::Mac;
use super::monitor::{display_bounds, to_bounds, work_area};
use super::process::process_path;
use crate::{Bounds, Unsupported, WindowAction, WindowInfo, WindowNative};

/// What the list of windows knows. It has no titles without one more permission.
struct Listed {
    wid: i64,
    pid: i32,
    /// 0 for normal windows, others are e.g. the menu bar.
    layer: i64,
    opacity: f64,
    bounds: CGRect,
}

impl WindowNative for Mac {
    fn set_window_active(&self, wid: i64) -> Result<()> {
        let (listed, window) = find_element(wid)?;
        let app = Element::of_process(listed.pid);
        if app.is("AXHidden") {
            app.set("AXHidden", false)?;
        }
        if window.is("AXMinimized") {
            window.set("AXMinimized", false)?;
        }
        // not every window has it
        let _ = window.set("AXMain", true);
        window.raise()?;
        app.set("AXFrontmost", true)?;
        // keys would still go to the old one
        for _ in 0..50 {
            if active_window() == Some(wid) {
                return Ok(());
            }
            sleep(Duration::from_millis(10));
        }
        bail!("macOS didn't focus this window")
    }

    fn get_window_active_id(&self) -> Result<i64> {
        // some apps don't answer, then it's the first normal window
        let front = || {
            let windows = list(CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements);
            windows.iter().find(|window| window.layer == 0 && window.opacity > 0.0).map(|window| window.wid)
        };
        active_window().or_else(front).context("There is no active window")
    }

    /// Windows on other desktops of Mission Control are missing.
    fn get_windows_by_process_id(&self, pid: i64) -> Result<Vec<i64>> {
        let windows = Element::of_process(i32::try_from(pid)?).windows();
        Ok(windows.iter().filter_map(Element::window_id).collect())
    }

    fn set_window_state(&self, wid: i64, action: WindowAction) -> Result<()> {
        let (listed, window) = find_element(wid)?;
        let app = Element::of_process(listed.pid);
        match action {
            // macOS only hides whole apps
            WindowAction::Show => app.set("AXHidden", false),
            WindowAction::Hide => app.set("AXHidden", true),
            WindowAction::Minimize => window.set("AXMinimized", true),
            WindowAction::Restore => {
                if window.is("AXMinimized") {
                    return window.set("AXMinimized", false);
                }
                let before = self.before_maximize.borrow_mut().remove(&wid);
                before.map_or(Ok(()), |bounds| set_bounds(&window, bounds))
            }
            WindowAction::Maximize => {
                if window.is("AXMinimized") {
                    window.set("AXMinimized", false)?;
                }
                let current = to_bounds(window.bounds().unwrap_or(listed.bounds));
                let target = display_of(current, &display_bounds()?).context("There is no display")?;
                let target = work_area(target).map_or(target, |(area, _)| area);
                if current != target {
                    self.before_maximize.borrow_mut().insert(wid, current);
                }
                set_bounds(&window, target)
            }
        }
    }

    fn get_window_info(&self, wid: i64) -> Result<WindowInfo> {
        let listed = find(wid)?;
        let element = element_of(&listed);
        // the list is updated a bit later
        let bounds = element.as_ref().and_then(Element::bounds).unwrap_or(listed.bounds);
        Ok(WindowInfo {
            wid,
            pid: Some(listed.pid.into()),
            path: Some(process_path(listed.pid.into())?),
            bounds: to_bounds(bounds),
            opacity: listed.opacity,
            title: element.and_then(|element| element.text("AXTitle")).unwrap_or_default(),
            parent_wid: 0,
        })
    }

    fn set_window_bounds(&self, wid: i64, bounds: Bounds) -> Result<()> {
        let (_, window) = find_element(wid)?;
        ensure!(bounds.width > 0 && bounds.height > 0, "Invalid window dimensions");
        set_bounds(&window, bounds)
    }

    /// Only apps themselves can do it.
    fn set_window_opacity(&self, wid: i64, _: f64) -> Result<()> {
        find(wid)?;
        Err(Unsupported("setWindowOpacity").into())
    }
}

/// macOS makes a window smaller if it doesn't fit the display where it is now, so the size is set again after moving.
fn set_bounds(window: &Element, bounds: Bounds) -> Result<()> {
    let size = CGSize { width: bounds.width.into(), height: bounds.height.into() };
    window.set_size(size)?;
    window.set_position(CGPoint { x: bounds.x.into(), y: bounds.y.into() })?;
    window.set_size(size)
}

fn active_window() -> Option<i64> {
    // the one of the system is the app that gets keys
    let app = Element::of_system().child("AXFocusedApplication")?;
    Element::of_process(app.pid()?).child("AXFocusedWindow")?.window_id()
}

fn find(wid: i64) -> Result<Listed> {
    const NOT_FOUND: &str = "Window with current id not found";
    // asking for a single window doesn't find minimized ones
    let windows = list(CGWindowListOption::OptionAll);
    windows.into_iter().find(|window| window.wid == wid).context(NOT_FOUND)
}

fn element_of(listed: &Listed) -> Option<Element> {
    let windows = Element::of_process(listed.pid).windows();
    windows.into_iter().find(|window| window.window_id() == Some(listed.wid))
}

fn find_element(wid: i64) -> Result<(Listed, Element)> {
    let listed = find(wid)?;
    let element = element_of(&listed)
        .context("macOS doesn't allow to control this window, it may be on another desktop of Mission Control")?;
    Ok((listed, element))
}

/// The display that has the biggest part of the window.
fn display_of(window: Bounds, displays: &[Bounds]) -> Option<Bounds> {
    let common = |start: i32, length: i32, other_start: i32, other_length: i32| {
        i64::from(((start + length).min(other_start + other_length) - start.max(other_start)).max(0))
    };
    let area = |display: &&Bounds| {
        common(window.x, window.width, display.x, display.width)
            * common(window.y, window.height, display.y, display.height)
    };
    // the first one is the main one, and `max_by_key` takes the last of equal ones
    displays.iter().rev().max_by_key(area).copied()
}

/// From front to back.
fn list(option: CGWindowListOption) -> Vec<Listed> {
    let Some(windows) = CGWindowListCopyWindowInfo(option, 0) else { return Vec::new() };
    // SAFETY: it's a list of dictionaries with strings as keys
    let windows = unsafe { CFRetained::cast_unchecked::<CFArray<CFDictionary<CFString, CFType>>>(windows) };
    windows.iter().filter_map(|window| to_listed(&window)).collect()
}

fn to_listed(window: &CFDictionary<CFString, CFType>) -> Option<Listed> {
    let number = |key: &CFString| window.get(key)?.downcast::<CFNumber>().ok();
    // SAFETY: the names are constants, and the rectangle is valid during the call
    unsafe {
        let mut bounds = CGRect::ZERO;
        let dictionary = window.get(kCGWindowBounds)?.downcast::<CFDictionary>().ok()?;
        Some(Listed {
            wid: number(kCGWindowNumber)?.as_i64()?,
            pid: number(kCGWindowOwnerPID)?.as_i32()?,
            layer: number(kCGWindowLayer)?.as_i64()?,
            opacity: number(kCGWindowAlpha)?.as_f64()?,
            bounds: CGRectMakeWithDictionaryRepresentation(Some(&dictionary), &raw mut bounds).then_some(bounds)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_belongs_to_the_display_with_its_biggest_part() {
        let bounds = |x, y, width, height| Bounds { x, y, width, height };
        let displays = [bounds(0, 0, 1000, 800), bounds(1000, 0, 1000, 800)];
        assert_eq!(display_of(bounds(700, 10, 400, 300), &displays), Some(displays[0]));
        assert_eq!(display_of(bounds(900, 10, 400, 300), &displays), Some(displays[1]));
        assert_eq!(display_of(bounds(-5000, 0, 10, 10), &displays), Some(displays[0]));
    }
}
