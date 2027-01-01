use std::ffi::OsString;

use anyhow::{Result, ensure};
use objc2_application_services::{AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFRunLoop};

/// macOS only allows some calls on the main thread, and only while it waits for events. So `app` gets another thread.
/// It has to end the process itself.
pub fn run_app(app: impl FnOnce() + Send + 'static) {
    // as big as the one of the main thread
    let thread = std::thread::Builder::new().name("app".to_owned()).stack_size(8 * 1024 * 1024);
    thread.spawn(app).expect("app thread");
    CFRunLoop::run();
}

pub fn prepare_console() {}

pub fn prepare_process() {}

/// Without it macOS ignores all keys and clicks, and hides windows of other apps. Opens the system dialog.
pub fn check_permissions() -> Result<()> {
    // SAFETY: that's the type this option has
    let trusted = unsafe {
        let options = CFDictionary::from_slices(&[kAXTrustedCheckOptionPrompt], &[CFBoolean::new(true)]);
        AXIsProcessTrustedWithOptions(Some(options.as_opaque()))
    };
    ensure!(
        trusted,
        "This app isn't allowed to control this Mac. Turn it on in System Settings > Privacy & Security > \
         Accessibility and start it again. If you start it in a terminal, turn on the terminal instead"
    );
    Ok(())
}

/// Only Windows needs it.
pub fn restart_as_admin(_arguments: &[OsString]) -> Result<bool> {
    Ok(false)
}

/// Only Windows closes the window together with the app.
pub fn wait_for_key() {}
