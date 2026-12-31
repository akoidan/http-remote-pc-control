use anyhow::Result;

pub fn prepare_console() {}

pub fn prepare_process() {}

pub fn check_permissions() -> Result<()> {
    Ok(())
}

/// Only Windows closes the window together with the app.
pub fn wait_for_key() {}
