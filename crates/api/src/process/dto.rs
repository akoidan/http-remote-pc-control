use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, JsonSchema)]
#[schemars(inline)]
pub struct ProcessId {
    pub pid: i64,
}

/// Process information
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(inline)]
pub struct Memory {
    /// Current amount of memory used by the process in Bytes. This is actual memory currently resident in RAM that belongs to this process
    pub working_set_size: i64,
    /// Maximum Amount of physical Ram the process has ever used
    pub peak_working_set_size: i64,
    /// Memory that is private to this process (not shareable with other processes). E.g. heap/stacks
    pub private_usage: i64,
    /// Total virtual memory used by the process (including paged to disk)
    pub page_file_usage: i64,
}

/// Process information. TotalCPU time = kernelTime + userTime
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(inline)]
pub struct Times {
    /// 100-nanoseconds since 1601-01-01 (Windows FILETIME format)
    pub creation_time: i64,
    /// Total time the process has spent executing in kernel mode (100-nanoseconds)
    pub kernel_time: i64,
    /// Total time the process has spend executing in user mode
    pub user_time: i64,
}

/// Process information
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename = "ProcessResponseDto")]
pub struct ProcessResponse {
    /// Process ID
    pub pid: i64,
    /// Parent process ID
    pub parent_pid: i64,
    /// Total threads count created by this process
    pub thread_count: i64,
    /// Executable file path
    pub path: String,
    /// Whether proces has admin permissions
    pub is_elevated: bool,
    pub memory: Memory,
    pub times: Times,
    /// List of all windows id of the process
    pub wids: Vec<i64>,
}

impl ProcessResponse {
    pub fn new(info: native::ProcessInfo, wids: Vec<i64>) -> Self {
        Self {
            pid: info.pid,
            parent_pid: info.parent_pid,
            thread_count: info.thread_count,
            path: info.path,
            is_elevated: info.is_elevated,
            memory: Memory {
                working_set_size: info.memory.working_set_size,
                peak_working_set_size: info.memory.peak_working_set_size,
                private_usage: info.memory.private_usage,
                page_file_usage: info.memory.page_file_usage,
            },
            times: Times {
                creation_time: info.times.creation_time,
                kernel_time: info.times.kernel_time,
                user_time: info.times.user_time,
            },
            wids,
        }
    }
}

/// Information about created process
#[derive(Debug, Default, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(rename = "CreateProcessResponseDto")]
pub struct CreateProcessResponse {
    /// Process ID
    pub pid: i64,
    /// Only with `returnOutput`. Missing if the program was killed by a signal
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// What the program has printed, normal text and errors. Only with `returnOutput`, and not more than 1 MB
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, Validate, JsonSchema)]
#[garde(allow_unvalidated)]
#[serde(rename_all = "camelCase")]
#[schemars(rename = "LaunchExeRequestDto")]
pub struct LaunchExeRequest {
    /// Path to executable
    pub path: String,
    /// Command line arguments
    #[serde(default)]
    pub arguments: Vec<String>,
    /// If set to true, after this timeout if process not finished error will be thrown.
    #[serde(default)]
    pub wait_till_finish: bool,
    /// Blocks current request execution for this time in miliseconds. If waitTillFinish = false awaits this timeout before getting process id. If waitTillFinish = true awaits maximum of this timeout to allow process to finish. If process failed to finish before it, throws error.
    #[serde(default = "default_wait_timeout")]
    pub wait_timeout: f64,
    /// Returns the exit code and what the program has printed. Waits for it like `waitTillFinish`, so `waitTimeout` has to be long enough. Other exit codes than 0 aren't an error then
    #[serde(default)]
    pub return_output: bool,
}

fn default_wait_timeout() -> f64 {
    300.0
}

#[derive(Debug, Deserialize, Validate, JsonSchema)]
#[schemars(inline)]
pub struct ExecutableNameRequest {
    /// Process name. Allows only specific symbols due to security reasons
    #[garde(pattern(r"^[a-zA-Z0-9._ -]+$"))]
    pub name: String,
}
