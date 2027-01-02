use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStrExt;

use anyhow::{Context, Result, ensure};
use tracing::{debug, info, warn};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Console::{
    CONSOLE_MODE, ENABLE_EXTENDED_FLAGS, ENABLE_INSERT_MODE, ENABLE_QUICK_EDIT_MODE,
    ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetConsoleProcessList, GetStdHandle, INPUT_RECORD, KEY_EVENT,
    ReadConsoleInputW, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetConsoleMode,
};
use windows::Win32::System::Threading::{
    ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentProcess, OpenProcessToken, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, SetPriorityClass,
    SetProcessInformation,
};
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

/// Only macOS needs the main thread for itself.
pub fn run_app(app: impl FnOnce() + Send + 'static) {
    app();
}

/// Turns on colors, and turns off QuickEdit: with it a click in the console pauses the output.
pub fn prepare_console() {
    for output in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // fails if it's redirected to a file, colors aren't needed there
        let _ = change_console_mode(output, |mode| mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
    }
    let input = |mode: CONSOLE_MODE| {
        CONSOLE_MODE(mode.0 & !ENABLE_QUICK_EDIT_MODE.0 & !ENABLE_INSERT_MODE.0) | ENABLE_EXTENDED_FLAGS
    };
    match change_console_mode(STD_INPUT_HANDLE, input) {
        Ok(()) => debug!("Disabled QuickEdit"),
        Err(e) => debug!("Failed to disable QuickEdit: {e}"),
    }
}

fn change_console_mode(
    handle: windows::Win32::System::Console::STD_HANDLE,
    change: impl Fn(CONSOLE_MODE) -> CONSOLE_MODE,
) -> windows::core::Result<()> {
    let mut mode = CONSOLE_MODE::default();
    unsafe {
        let handle = GetStdHandle(handle)?;
        GetConsoleMode(handle, &mut mode)?;
        SetConsoleMode(handle, change(mode))
    }
}

/// Windows slows down apps in the background and may stop delivering requests to them.
pub fn prepare_process() {
    // Windows 11 does it if the window is covered or minimized (EcoQoS). Controlling the policy with an empty state
    // opts this process out of it.
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        StateMask: 0,
    };
    let size = size_of_val(&state) as u32;
    let pointer = (&raw const state).cast::<c_void>();
    match unsafe { SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, pointer, size) } {
        Ok(()) => debug!("Disabled power throttling"),
        Err(e) => warn!("Failed to disable power throttling: {e}"),
    }
    if let Err(e) = unsafe { SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS) } {
        warn!("Failed to raise the process priority: {e}");
    }
}

pub fn check_permissions() -> Result<()> {
    ensure!(
        is_elevated(unsafe { GetCurrentProcess() })?,
        "Current process have to be run as administrator. Some api might be also available only from admin powershell \
         and they wont work from m2-> run as admin or admin cmd"
    );
    Ok(())
}

/// Windows asks the user for permission and starts this app again in a new window. False if it's admin already.
pub fn restart_with_rights(arguments: &[OsString]) -> Result<bool> {
    if is_elevated(unsafe { GetCurrentProcess() })? {
        return Ok(false);
    }
    info!("Asking Windows for administrator rights");
    let file: Vec<u16> = std::env::current_exe()?.as_os_str().encode_wide().chain([0]).collect();
    let parameters = command_line(arguments);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // this process exits right after it
        fMask: SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.context("This app has to be run as administrator")?;
    Ok(true)
}

/// Windows passes all arguments as one string, with a zero at the end.
fn command_line(arguments: &[OsString]) -> Vec<u16> {
    let (quote, backslash) = (u16::from(b'"'), u16::from(b'\\'));
    let mut line = Vec::new();
    for argument in arguments {
        line.push(quote);
        let mut backslashes = 0;
        for c in argument.encode_wide() {
            if c == quote {
                // the ones before a quote have to be doubled, and the quote itself needs one
                line.extend(std::iter::repeat_n(backslash, backslashes + 1));
            }
            backslashes = if c == backslash { backslashes + 1 } else { 0 };
            line.push(c);
        }
        line.extend(std::iter::repeat_n(backslash, backslashes));
        line.extend([quote, u16::from(b' ')]);
    }
    line.push(0);
    line
}

pub fn is_elevated(process: HANDLE) -> Result<bool> {
    let mut token = HANDLE::default();
    let mut elevation = TOKEN_ELEVATION::default();
    let size = size_of::<TOKEN_ELEVATION>() as u32;
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut token)?;
        let pointer = (&raw mut elevation).cast::<c_void>();
        let result = GetTokenInformation(token, TokenElevation, Some(pointer), size, &mut 0);
        CloseHandle(token)?;
        result?;
    }
    Ok(elevation.TokenIsElevated != 0)
}

/// A window that was opened only for this app closes together with it, before anybody can read the text. Happens after
/// a double click, and if Windows starts the app as administrator from an ordinary terminal. Doesn't wait in a terminal
/// that stays open.
pub fn wait_for_key() {
    // the number of programs that use this console, also if there are more than fit in
    if unsafe { GetConsoleProcessList(&mut [0; 2]) } != 1 {
        return;
    }
    let Ok(input) = (unsafe { GetStdHandle(STD_INPUT_HANDLE) }) else { return };
    let mut mode = CONSOLE_MODE::default();
    if unsafe { GetConsoleMode(input, &mut mode) }.is_err() {
        return; // not a console
    }
    println!("Press any key to exit...");
    let mut records = [INPUT_RECORD::default()];
    let mut count = 0;
    while unsafe { ReadConsoleInputW(input, &mut records, &mut count) }.is_ok() {
        if u32::from(records[0].EventType) == KEY_EVENT && unsafe { records[0].Event.KeyEvent }.bKeyDown.as_bool() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::UI::Shell::CommandLineToArgvW;

    use super::*;

    #[test]
    fn windows_splits_the_command_line_into_the_same_arguments() {
        let arguments = ["--config-dir", r"C:\My folder\", r"C:\a", r#"say \"hi\\""#, "", "ключ"];
        let line: Vec<u16> = [u16::from(b'a'), u16::from(b' ')]
            .into_iter()
            .chain(command_line(&arguments.map(OsString::from)))
            .collect();
        let mut count = 0;
        let parsed: Vec<String> = unsafe {
            let list = CommandLineToArgvW(PCWSTR(line.as_ptr()), &mut count);
            let parsed = (1..count as usize).map(|i| (*list.add(i)).to_string().unwrap()).collect();
            LocalFree(Some(HLOCAL(list.cast())));
            parsed
        };
        assert_eq!(parsed, arguments);
    }
}
