use std::sync::Arc;

use anyhow::Result;
use axum::http::StatusCode;
use tracing::{debug, info};

use crate::error::ApiError;
use crate::process::dto::{CreateProcessResponse, LaunchExeRequest, ProcessResponse};
use crate::run::{Unlogged, run};
use crate::{ExecuteService, NativeThread};

#[derive(Clone)]
pub struct ProcessService {
    native: NativeThread,
    execute: Arc<dyn ExecuteService>,
}

impl ProcessService {
    pub fn new(native: NativeThread, execute: Arc<dyn ExecuteService>) -> Self {
        Self { native, execute }
    }

    pub async fn create_process(&self, data: LaunchExeRequest) -> Result<CreateProcessResponse, ApiError> {
        let work = async {
            let value = self.execute.launch_exe(data.clone()).await?;
            // the output can be long and private
            let code = value.exit_code.map(|code| format!(", exit code {code}")).unwrap_or_default();
            Ok(Unlogged { shown: format!("pid {}{code}", value.pid), value })
        };
        Ok(run("createProcess", (&data,), work).await?.value)
    }

    pub async fn get_process_info(&self, pid: i64) -> Result<ProcessResponse, ApiError> {
        let work = self.native.run(move |native| {
            Ok(ProcessResponse::new(native.get_process_info(pid)?, native.get_windows_by_process_id(pid)?))
        });
        run("getProcessInfo", [pid], work).await
    }

    pub async fn kill_exe_by_name(&self, name: String) -> Result<(), ApiError> {
        self.kill(name.clone(), move |execute| execute.kill_exe_by_name(&name)).await
    }

    pub async fn kill_exe_by_pid(&self, pid: i64) -> Result<(), ApiError> {
        self.kill(pid.to_string(), move |execute| execute.kill_exe_by_pid(pid)).await
    }

    pub async fn find_pid_by_name(&self, name: String) -> Result<Vec<i64>, ApiError> {
        let text = name.clone();
        let pids = self.blocking(move |execute| execute.find_pid_by_name(&name)).await?;
        debug!("Process \"{text}\" returned {pids:?}");
        Ok(pids)
    }

    async fn kill(
        &self,
        target: String,
        work: impl FnOnce(&dyn ExecuteService) -> Result<usize> + Send + 'static,
    ) -> Result<(), ApiError> {
        info!("Kill {target}");
        if self.blocking(work).await? == 0 {
            let message = format!("Unable to kill \"{target}\" since it's not found");
            return Err(ApiError::new(StatusCode::BAD_REQUEST, message));
        }
        Ok(())
    }

    /// These are slow, key presses don't wait for them.
    async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn ExecuteService) -> Result<T> + Send + 'static,
    ) -> Result<T, ApiError> {
        let execute = self.execute.clone();
        let result = tokio::task::spawn_blocking(move || work(&*execute)).await;
        result.map_err(anyhow::Error::from).flatten().map_err(|e| {
            tracing::error!("{e:#}");
            ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"))
        })
    }
}
