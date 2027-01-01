//! Calls to the operating system.

#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod os;
#[cfg(windows)]
#[path = "win32/mod.rs"]
mod os;

mod model;

pub use model::*;
pub use os::file::{set_file_mode, set_file_owner};
pub use os::module::create;
pub use os::process::{detach, find_pid_by_name, kill_by_name, kill_by_pid};
pub use os::startup::{check_permissions, prepare_console, prepare_process, restart_as_admin, wait_for_key};
