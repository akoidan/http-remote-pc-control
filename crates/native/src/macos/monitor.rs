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
        to_bounds(rect)
    };
    let screen = screens.iter().find(|screen| flip(screen.frame()) == display)?;
    Some((flip(screen.visibleFrame()), screen.backingScaleFactor()))
}
