use anyhow::{Context, Result, ensure};
use dispatch2::run_on_main;
use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_core_foundation::CGRect;
use objc2_core_graphics::{CGDisplayBounds, CGError, CGGetActiveDisplayList, CGMainDisplayID};

use super::module::Mac;
use crate::{Bounds, MonitorInfo, MonitorNative};

/// Everything is in points. A Retina display has twice as many pixels, `scale` is 2 then.
impl MonitorNative for Mac {
    fn get_monitors(&self) -> Result<Vec<i64>> {
        Ok(displays()?.into_iter().map(i64::from).collect())
    }

    fn get_monitor_info(&self, mid: i64) -> Result<MonitorInfo> {
        let display = displays()?.into_iter().find(|&id| i64::from(id) == mid);
        let display = display.context("Monitor with current id not found")?;
        let bounds = to_bounds(CGDisplayBounds(display));
        let (work_area, scale) = work_area(bounds).unwrap_or((bounds, 1.0));
        Ok(MonitorInfo { bounds, work_area, scale, is_primary: display == CGMainDisplayID() })
    }

    fn get_main_monitor(&self) -> Result<i64> {
        Ok(CGMainDisplayID().into())
    }
}

fn displays() -> Result<Vec<u32>> {
    let (mut ids, mut count) = ([0; 32], 0);
    // SAFETY: there's place for 32
    let error = unsafe { CGGetActiveDisplayList(32, ids.as_mut_ptr(), &raw mut count) };
    ensure!(error == CGError::Success, "CGGetActiveDisplayList failed: {}", error.0);
    Ok(ids[..count as usize].to_vec())
}

pub fn display_bounds() -> Result<Vec<Bounds>> {
    Ok(displays()?.into_iter().map(|display| to_bounds(CGDisplayBounds(display))).collect())
}

pub fn to_bounds(rect: CGRect) -> Bounds {
    Bounds {
        x: rect.origin.x.round() as i32,
        y: rect.origin.y.round() as i32,
        width: rect.size.width.round() as i32,
        height: rect.size.height.round() as i32,
    }
}

/// The Dock can end between two points, and windows can't cover it.
fn inner_bounds(rect: CGRect) -> Bounds {
    let (x, y) = (rect.origin.x.ceil(), rect.origin.y.ceil());
    let right = (rect.origin.x + rect.size.width).floor();
    let bottom = (rect.origin.y + rect.size.height).floor();
    Bounds { x: x as i32, y: y as i32, width: (right - x) as i32, height: (bottom - y) as i32 }
}

/// Without the menu bar and the Dock, and the scale. Nothing if AppKit doesn't know this display yet.
pub fn work_area(display: Bounds) -> Option<(Bounds, f64)> {
    run_on_main(|main_thread| find_screen(display, main_thread))
}

fn find_screen(display: Bounds, main_thread: MainThreadMarker) -> Option<(Bounds, f64)> {
    let screens = NSScreen::screens(main_thread);
    // AppKit counts from the bottom of the first screen
    let first = screens.firstObject()?.frame();
    let flip = |mut rect: CGRect| {
        rect.origin.y = first.size.height - rect.origin.y - rect.size.height;
        rect
    };
    let screen = screens.iter().find(|screen| to_bounds(flip(screen.frame())) == display)?;
    Some((inner_bounds(flip(screen.visibleFrame())), screen.backingScaleFactor()))
}

#[cfg(test)]
mod tests {
    use objc2_core_foundation::{CGPoint, CGSize};

    use super::*;

    #[test]
    fn the_work_area_never_covers_the_dock() {
        let rect = |x, y, width, height| CGRect { origin: CGPoint { x, y }, size: CGSize { width, height } };
        let area = inner_bounds(rect(0.0, 25.0, 1024.0, 683.5));
        assert_eq!(area, Bounds { x: 0, y: 25, width: 1024, height: 683 });
        let area = inner_bounds(rect(60.5, -1055.0, 1859.5, 1055.0));
        assert_eq!(area, Bounds { x: 61, y: -1055, width: 1859, height: 1055 });
    }
}
