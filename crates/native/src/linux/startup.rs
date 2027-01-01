use std::ffi::OsString;

use anyhow::Result;

pub fn prepare_console() {}

pub fn prepare_process() {}

pub fn check_permissions() -> Result<()> {
    Ok(())
}

/// Only Windows needs it.
pub fn restart_as_admin(_arguments: &[OsString]) -> Result<bool> {
    Ok(false)
}

/// Only Windows closes the window together with the app.
pub fn wait_for_key() {}
