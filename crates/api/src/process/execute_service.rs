use std::io::Read;
use std::pin::Pin;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use tracing::{debug, info};

use crate::process::dto::{CreateProcessResponse, LaunchExeRequest};

const LONGEST_OUTPUT: usize = 1024 * 1024;
/// Programs that were started by the program can keep its output open forever.
const REST_OF_OUTPUT: Duration = Duration::from_millis(500);

type Launched = Pin<Box<dyn Future<Output = Result<CreateProcessResponse>> + Send>>;

/// Starts, finds and stops programs. Tests use a fake one.
pub trait ExecuteService: Send + Sync {
    fn launch_exe(&self, data: LaunchExeRequest) -> Launched;
    /// Returns how many were killed.
    fn kill_exe_by_name(&self, name: &str) -> Result<usize>;
    /// Returns how many were killed.
    fn kill_exe_by_pid(&self, pid: i64) -> Result<usize>;
    fn find_pid_by_name(&self, name: &str) -> Result<Vec<i64>>;
}

pub struct OsExecuteService;

impl ExecuteService for OsExecuteService {
    fn launch_exe(&self, data: LaunchExeRequest) -> Launched {
        if data.return_output { Box::pin(run_program(data)) } else { Box::pin(launch_exe(data)) }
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

async fn launch_exe(data: LaunchExeRequest) -> Result<CreateProcessResponse> {
    info!("Launching: \x1b[35m{} {}", data.path, data.arguments.join(" "));
    let mut command = Command::new(&data.path);
    command.args(&data.arguments).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // it keeps running after this app exits
    native::detach(&mut command);
    let mut child = tokio::process::Command::from(command).spawn().context("Failed to start process")?;
    let pid = child.id().context("Failed to start process")?;
    // most problems show up right after the start
    match tokio::time::timeout(longest_wait(&data), child.wait()).await {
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
    Ok(CreateProcessResponse { pid: pid.into(), ..Default::default() })
}

fn longest_wait(data: &LaunchExeRequest) -> Duration {
    Duration::from_secs_f64(data.wait_timeout.clamp(1.0, 86_400_000.0) / 1000.0)
}

async fn run_program(data: LaunchExeRequest) -> Result<CreateProcessResponse> {
    info!("Running: \x1b[35m{} {}", data.path, data.arguments.join(" "));
    // one pipe for both, so the lines stay in order
    let (mut reader, writer) = std::io::pipe()?;
    let mut command = Command::new(&data.path);
    command.args(&data.arguments).stdin(Stdio::null()).stdout(writer.try_clone()?).stderr(writer);
    native::hide_console(&mut command);
    // the command has our side of the pipe, and it's dropped here
    let mut child = tokio::process::Command::from(command).spawn().context("Failed to start process")?;
    let pid = child.id().context("Failed to start process")?;
    let output = Arc::new(Mutex::new(Vec::new()));
    let (finish, finished) = tokio::sync::oneshot::channel::<()>();
    std::thread::Builder::new().name("output".to_owned()).spawn({
        let output = output.clone();
        move || {
            let mut chunk = [0; 8192];
            while let Ok(length @ 1..) = reader.read(&mut chunk) {
                let mut output = output.lock().unwrap_or_else(PoisonError::into_inner);
                // the rest is also read, otherwise the program would wait
                let free = LONGEST_OUTPUT - output.len();
                output.extend_from_slice(&chunk[..length.min(free)]);
            }
            drop(finish);
        }
    })?;
    let Ok(status) = tokio::time::timeout(longest_wait(&data), child.wait()).await else {
        bail!("Process {pid} is still running after awaiting {}ms", data.wait_timeout)
    };
    let exit_code = status?.code();
    let _ = tokio::time::timeout(REST_OF_OUTPUT, finished).await;
    let output = native::program_text(&output.lock().unwrap_or_else(PoisonError::into_inner));
    Ok(CreateProcessResponse { pid: pid.into(), exit_code, output: Some(output) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(script: &str, wait_till_finish: bool, wait_timeout: f64) -> LaunchExeRequest {
        let (path, flag) = if cfg!(windows) { ("cmd", "/c") } else { ("sh", "-c") };
        let arguments = vec![flag.to_owned(), script.to_owned()];
        LaunchExeRequest { path: path.to_owned(), arguments, wait_till_finish, wait_timeout, return_output: false }
    }

    #[tokio::test]
    async fn waits_for_programs() {
        let slow = if cfg!(windows) { "ping -n 2 127.0.0.1" } else { "sleep 1" };
        let error = |result: Result<CreateProcessResponse>| result.unwrap_err().to_string();
        assert!(launch_exe(shell("exit 0", true, 5000.0)).await.unwrap().pid > 0);
        assert_eq!(error(launch_exe(shell("exit 3", false, 5000.0)).await), "Process exit with code 3");
        assert!(launch_exe(shell(slow, false, 100.0)).await.unwrap().pid > 0);
        assert!(error(launch_exe(shell(slow, true, 100.0)).await).ends_with("still running after awaiting 100ms"));
        let missing = LaunchExeRequest { path: "no-such-program".to_owned(), ..shell("", false, 100.0) };
        assert!(error(launch_exe(missing).await).starts_with("Failed to start process"));
    }

    #[tokio::test]
    async fn returns_the_output() {
        let run = async |script: &str| run_program(shell(script, false, 10_000.0)).await.unwrap();
        let result = run("echo one&& echo two>&2&& echo three&& exit 3").await;
        let output = result.output.unwrap();
        assert_eq!(output.split_whitespace().collect::<Vec<_>>(), ["one", "two", "three"]);
        assert_eq!(result.exit_code, Some(3));
        let nothing = run("exit 0").await;
        assert_eq!((nothing.exit_code, nothing.output.as_deref()), (Some(0), Some("")));
        // more than a pipe can hold
        let long = if cfg!(windows) { "for /L %i in (1,1,9000) do @echo 1234567890" } else { "seq 1000000 1009000" };
        assert!(run(long).await.output.unwrap().len() > 70_000);
        let slow = if cfg!(windows) { "ping -n 3 127.0.0.1" } else { "sleep 2" };
        let error = run_program(shell(slow, false, 100.0)).await.unwrap_err().to_string();
        assert!(error.ends_with("still running after awaiting 100ms"), "{error}");
    }
}
