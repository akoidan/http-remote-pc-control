use crate::NativeThread;
use crate::error::ApiError;
use crate::monitor::dto::MonitorInfoResponse;
use crate::run::run;

#[derive(Clone)]
pub struct MonitorService {
    native: NativeThread,
}

impl MonitorService {
    pub fn new(native: NativeThread) -> Self {
        Self { native }
    }

    pub async fn get_monitors(&self) -> Result<Vec<i64>, ApiError> {
        run("getMonitors", [(); 0], self.native.run(|native| native.get_monitors())).await
    }

    pub async fn get_monitor_info(&self, mid: i64) -> Result<MonitorInfoResponse, ApiError> {
        let work = self.native.run(move |native| Ok(native.get_monitor_info(mid)?.into()));
        run("getMonitorInfo", [mid], work).await
    }
}
