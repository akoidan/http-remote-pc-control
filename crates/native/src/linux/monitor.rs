use anyhow::Result;

use super::module::Linux;
use crate::{Bounds, MonitorInfo, MonitorNative, Unsupported};

/// Only knows the whole screen.
impl MonitorNative for Linux {
    fn get_monitors(&self) -> Result<Vec<i64>> {
        Err(Unsupported("getMonitors").into())
    }

    fn get_monitor_info(&self, _: i64) -> Result<MonitorInfo> {
        let screen = self.screen();
        let bounds =
            Bounds { x: 0, y: 0, width: screen.width_in_pixels.into(), height: screen.height_in_pixels.into() };
        Ok(MonitorInfo { bounds, work_area: bounds, scale: 1.0, is_primary: true })
    }

    fn get_main_monitor(&self) -> Result<i64> {
        Ok(0)
    }
}
