use aide::axum::ApiRouter;
use aide::axum::routing::get_with;
use axum::Json;
use axum::extract::State;

use crate::Services;
use crate::error::ApiError;
use crate::monitor::dto::{MonitorId, MonitorInfoResponse};
use crate::monitor::service::MonitorService;
use crate::valid::PathId;

pub fn routes() -> ApiRouter<Services> {
    ApiRouter::new()
        .api_route(
            "/monitor",
            get_with(get_monitors, |o| o.id("MonitorController_getMonitors").tag("Monitor").summary("List monitors")),
        )
        .api_route(
            "/monitor/{mid}/info",
            get_with(get_monitor_info, |o| {
                o.id("MonitorController_getMonitorInfo").tag("Monitor").summary("Get monitor info")
            }),
        )
}

async fn get_monitors(State(monitor): State<MonitorService>) -> Result<Json<Vec<i64>>, ApiError> {
    monitor.get_monitors().await.map(Json)
}

async fn get_monitor_info(
    State(monitor): State<MonitorService>,
    PathId(MonitorId { mid }): PathId<MonitorId>,
) -> Result<Json<MonitorInfoResponse>, ApiError> {
    monitor.get_monitor_info(mid).await.map(Json)
}
