use std::ffi::OsString;

use anyhow::Result;

/// Only macOS needs the main thread for itself.
pub fn run_app(app: impl FnOnce() + Send + 'static) {
    app();
}

pub fn prepare_console() {}

pub fn prepare_process() {}

pub fn check_permissions() -> Result<()> {
    Ok(())
}

/// Only Windows and macOS need it.
pub fn restart_with_rights(_arguments: &[OsString]) -> Result<bool> {
    Ok(false)
}

/// Only Windows closes the window together with the app.
pub fn wait_for_key() {}
