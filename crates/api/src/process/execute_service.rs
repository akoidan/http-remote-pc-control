use std::pin::Pin;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use tracing::{debug, info};

use crate::process::dto::LaunchExeRequest;

/// Starts, finds and stops programs. Tests use a fake one.
pub trait ExecuteService: Send + Sync {
    /// Returns the process id.
    fn launch_exe(&self, data: LaunchExeRequest) -> Pin<Box<dyn Future<Output = Result<i64>> + Send>>;
    /// Returns how many were killed.
    fn kill_exe_by_name(&self, name: &str) -> Result<usize>;
    /// Returns how many were killed.
    fn kill_exe_by_pid(&self, pid: i64) -> Result<usize>;
    fn find_pid_by_name(&self, name: &str) -> Result<Vec<i64>>;
}

pub struct OsExecuteService;

impl ExecuteService for OsExecuteService {
    fn launch_exe(&self, data: LaunchExeRequest) -> Pin<Box<dyn Future<Output = Result<i64>> + Send>> {
        Box::pin(launch_exe(data))
    }

    fn kill_exe_by_name(&self, name: &str) -> Result<usize> {
        native::kill_by_name(name)
    }

    fn kill_exe_by_pid(&self, pid: i64) -> Result<usize> {
        native::kill_by_pid(pid)
    }

    fn find_pid_by_name(&self, name: &str) -> Result<Vec<i64>> {
        native::find_pid_by_name(name)
    }
}

async fn launch_exe(data: LaunchExeRequest) -> Result<i64> {
    info!("Launching: \x1b[35m{} {}", data.path, data.arguments.join(" "));
    let mut command = Command::new(&data.path);
    command.args(&data.arguments).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // it keeps running after this app exits
    native::detach(&mut command);
    let mut child = tokio::process::Command::from(command).spawn().context("Failed to start process")?;
    let pid = child.id().context("Failed to start process")?;
    // most problems show up right after the start
    let wait = Duration::from_secs_f64(data.wait_timeout.clamp(1.0, 86_400_000.0) / 1000.0);
    match tokio::time::timeout(wait, child.wait()).await {
        Ok(status) => {
            let status = status?;
            if !status.success() {
                let code = status.code().map_or_else(|| status.to_string(), |code| code.to_string());
                bail!("Process exit with code {code}");
            }
        }
        Err(_) if data.wait_till_finish => {
            bail!("Process {pid} is still running after awaiting {}ms", data.wait_timeout)
        }
        Err(_) => debug!("Process started successfully: {}", data.path),
    }
    Ok(pid.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(script: &str, wait_till_finish: bool, wait_timeout: f64) -> LaunchExeRequest {
        let (path, flag) = if cfg!(windows) { ("cmd", "/c") } else { ("sh", "-c") };
        let arguments = vec![flag.to_owned(), script.to_owned()];
        LaunchExeRequest { path: path.to_owned(), arguments, wait_till_finish, wait_timeout }
    }

    #[tokio::test]
    async fn waits_for_programs() {
        let slow = if cfg!(windows) { "ping -n 2 127.0.0.1" } else { "sleep 1" };
        let error = |result: Result<i64>| result.unwrap_err().to_string();
        assert!(launch_exe(shell("exit 0", true, 5000.0)).await.unwrap() > 0);
        assert_eq!(error(launch_exe(shell("exit 3", false, 5000.0)).await), "Process exit with code 3");
        assert!(launch_exe(shell(slow, false, 100.0)).await.unwrap() > 0);
        assert!(error(launch_exe(shell(slow, true, 100.0)).await).ends_with("still running after awaiting 100ms"));
        let missing = LaunchExeRequest { path: "no-such-program".to_owned(), ..shell("", false, 100.0) };
        assert!(error(launch_exe(missing).await).starts_with("Failed to start process"));
    }
}
