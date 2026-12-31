use aide::axum::ApiRouter;
use aide::axum::routing::get_with;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;

use crate::Services;
use crate::error::ApiError;
use crate::process::dto::{CreateProcessResponse, ExecutableNameRequest, LaunchExeRequest, ProcessId, ProcessResponse};
use crate::process::service::ProcessService;
use crate::valid::{PathId, Valid, ValidQuery};

pub fn routes() -> ApiRouter<Services> {
    ApiRouter::new()
        .api_route(
            "/process/{pid}",
            get_with(get_process_info, |o| {
                o.id("ProcessController_getProcessInfo")
                    .tag("Process")
                    .summary("Gets process information along with windows attached to it")
            })
            .delete_with(kill_exe_by_pid, |o| {
                o.id("ProcessController_killExeByPid").tag("Process").summary("Kill process by PID")
            }),
        )
        .api_route(
            "/process",
            get_with(find_pid_by_name, |o| {
                o.id("ProcessController_findPidByName")
                    .tag("Process")
                    .summary("Searches procceses with specified executable name. Returns list of process ids")
            })
            .post_with(create_process, |o| {
                o.id("ProcessController_createProcess")
                    .tag("Process")
                    .summary("Launches an application")
                    .response::<201, Json<CreateProcessResponse>>()
            })
            .delete_with(kill_exe_by_name, |o| {
                o.id("ProcessController_killExeByName").tag("Process").summary("Kill process by name")
            }),
        )
}

async fn get_process_info(
    State(process): State<ProcessService>,
    PathId(ProcessId { pid }): PathId<ProcessId>,
) -> Result<Json<ProcessResponse>, ApiError> {
    process.get_process_info(pid).await.map(Json)
}

async fn create_process(
    State(process): State<ProcessService>,
    Valid(body): Valid<LaunchExeRequest>,
) -> Result<(StatusCode, Json<CreateProcessResponse>), ApiError> {
    Ok((StatusCode::CREATED, Json(process.create_process(body).await?)))
}

async fn kill_exe_by_name(
    State(process): State<ProcessService>,
    ValidQuery(query): ValidQuery<ExecutableNameRequest>,
) -> Result<StatusCode, ApiError> {
    process.kill_exe_by_name(query.name).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn find_pid_by_name(
    State(process): State<ProcessService>,
    ValidQuery(query): ValidQuery<ExecutableNameRequest>,
) -> Result<Json<Vec<i64>>, ApiError> {
    process.find_pid_by_name(query.name).await.map(Json)
}

async fn kill_exe_by_pid(
    State(process): State<ProcessService>,
    PathId(ProcessId { pid }): PathId<ProcessId>,
) -> Result<StatusCode, ApiError> {
    process.kill_exe_by_pid(pid).await?;
    Ok(StatusCode::NO_CONTENT)
}
