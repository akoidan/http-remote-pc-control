use std::ffi::{CString, OsString, c_int, c_short, c_void};
use std::os::unix::ffi::OsStrExt;
use std::ptr::{null, null_mut};

use anyhow::{Result, ensure};
use objc2_application_services::{AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFRunLoop};
use tracing::debug;

/// A double-clicked `.app` has no terminal, so it opens Terminal and starts itself there. True if it did that.
fn open_terminal() -> std::io::Result<bool> {
    // macOS only sets it to this for the app it has opened itself, programs in a terminal have the one of the terminal
    let service = std::env::var("XPC_SERVICE_NAME").unwrap_or_default();
    if !service.starts_with("application.com.github.akoidan.http-remote-pc-control.") {
        return Ok(false);
    }
    let program = std::env::current_exe()?;
    Ok(std::process::Command::new("/usr/bin/open").args(["-a", "Terminal"]).arg(program).status()?.success())
}

/// macOS only allows some calls on the main thread, and only while it waits for events. So `app` gets another thread.
/// It has to end the process itself.
pub fn run_app(app: impl FnOnce() + Send + 'static) {
    if open_terminal().unwrap_or(false) {
        return;
    }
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
        "This app isn't allowed to control this Mac. Turn on http-remote-pc-control in System Settings > Privacy & \
         Security > Accessibility and start it again. If macOS asks about your terminal, turn on the terminal instead"
    );
    Ok(())
}

/// macOS looks at the permission of the program that has started this one, usually a terminal. If that one isn't allowed,
/// this app starts again as a program of its own, so that only the app has to be allowed and not the whole terminal.
/// It's the same process in the same window. Only returns if that isn't needed or doesn't work.
pub fn restart_with_rights(arguments: &[OsString]) -> Result<bool> {
    // SAFETY: has no arguments
    if !unsafe { AXIsProcessTrusted() }
        && let Err(e) = restart_on_its_own(arguments)
    {
        debug!("The terminal has to be allowed, this app can't start on its own: {e:#}");
    }
    Ok(false)
}

fn restart_on_its_own(arguments: &[OsString]) -> Result<()> {
    type Disclaim = unsafe extern "C" fn(*mut libc::posix_spawnattr_t, c_int) -> c_int;
    let program = std::env::current_exe()?.into_os_string();
    let strings = [&program].into_iter().chain(arguments).map(|text| CString::new(text.as_bytes()));
    let strings = strings.collect::<Result<Vec<_>, _>>()?;
    let mut pointers: Vec<_> = strings.iter().map(|text| text.as_ptr().cast_mut()).collect();
    pointers.push(null_mut());
    let check = |code: c_int| if code == 0 { Ok(()) } else { Err(std::io::Error::from_raw_os_error(code)) };
    // SAFETY: the strings live until the end, and the list of them ends with a null. The function isn't documented, so
    // it's looked up: terminals and debuggers use it with these types, and without it there's an error
    unsafe {
        let disclaim = libc::dlsym(libc::RTLD_DEFAULT, c"responsibility_spawnattrs_setdisclaim".as_ptr());
        ensure!(!disclaim.is_null(), "this macOS doesn't have the function for it");
        let disclaim = std::mem::transmute::<*mut c_void, Disclaim>(disclaim);
        let mut attributes: libc::posix_spawnattr_t = null_mut();
        check(libc::posix_spawnattr_init(&raw mut attributes))?;
        // replaces this process instead of starting another one
        check(libc::posix_spawnattr_setflags(&raw mut attributes, libc::POSIX_SPAWN_SETEXEC as c_short))?;
        check(disclaim(&raw mut attributes, 1))?;
        let environment = *libc::_NSGetEnviron();
        check(libc::posix_spawn(
            null_mut(),
            pointers[0],
            null(),
            &raw const attributes,
            pointers.as_ptr(),
            environment,
        ))?;
    }
    Ok(())
}

/// Only Windows closes the window together with the app.
pub fn wait_for_key() {}
