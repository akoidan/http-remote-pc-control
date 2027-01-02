//! Calls to the operating system.

#[cfg(target_os = "linux")]
#[path = "linux/mod.rs"]
mod os;
#[cfg(target_os = "macos")]
#[path = "macos/mod.rs"]
mod os;
#[cfg(windows)]
#[path = "win32/mod.rs"]
mod os;

mod clipboard;
mod image;
mod model;
#[cfg(unix)]
mod unix;

pub use image::Image;
pub use model::*;
#[cfg(windows)]
pub use os::file::{set_file_mode, set_file_owner};
pub use os::module::create;
#[cfg(windows)]
pub use os::process::{detach, find_pid_by_name, hide_console, kill_by_name, kill_by_pid, program_text};
pub use os::startup::{
    check_permissions, prepare_console, prepare_process, restart_with_rights, run_app, wait_for_key,
};
#[cfg(unix)]
pub use unix::file::{set_file_mode, set_file_owner};
#[cfg(unix)]
pub use unix::process::{detach, find_pid_by_name, hide_console, kill_by_name, kill_by_pid, program_text};
