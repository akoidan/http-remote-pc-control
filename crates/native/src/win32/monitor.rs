use std::ffi::c_void;

use anyhow::{Context, Result};
use windows::Win32::Foundation::{LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::Shell::GetScaleFactorForMonitor;
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows::core::BOOL;

use super::module::Win32;
use crate::{Bounds, MonitorInfo, MonitorNative};

impl MonitorNative for Win32 {
    fn get_monitors(&self) -> Result<Vec<i64>> {
        let mut monitors: Vec<i64> = Vec::new();
        let list = LPARAM(&raw mut monitors as isize);
        unsafe { EnumDisplayMonitors(None, None, Some(add_monitor), list) }
            .ok()
            .context("Unable to enumarate monitors, winAPI returned error")?;
        Ok(monitors)
    }

    fn get_monitor_info(&self, mid: i64) -> Result<MonitorInfo> {
        let monitor = HMONITOR(mid as *mut c_void);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe { GetMonitorInfoW(monitor, &mut info) }.ok().context("Monitor not found")?;
        // 0 if it's unknown, as before
        let scale = unsafe { GetScaleFactorForMonitor(monitor) }.map_or(0, |scale| scale.0);
        Ok(MonitorInfo {
            bounds: info.rcMonitor.into(),
            work_area: info.rcWork.into(),
            scale: f64::from(scale) / 100.0,
            is_primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
        })
    }

    fn get_main_monitor(&self) -> Result<i64> {
        Ok(unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) }.0 as i64)
    }
}

unsafe extern "system" fn add_monitor(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    // SAFETY: `get_monitors` passes its list and waits
    unsafe { &mut *(list.0 as *mut Vec<i64>) }.push(monitor.0 as i64);
    true.into()
}

impl From<RECT> for Bounds {
    fn from(rect: RECT) -> Self {
        Self { x: rect.left, y: rect.top, width: rect.right - rect.left, height: rect.bottom - rect.top }
    }
}
