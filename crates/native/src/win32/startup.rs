use std::ffi::c_void;

use anyhow::{Result, ensure};
use tracing::{debug, info, warn};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Console::{
    CONSOLE_MODE, ENABLE_EXTENDED_FLAGS, ENABLE_INSERT_MODE, ENABLE_QUICK_EDIT_MODE,
    ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle, INPUT_RECORD, KEY_EVENT, ReadConsoleInputW,
    STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, SetConsoleMode,
};
use windows::Win32::System::Threading::{
    ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentProcess, OpenProcessToken, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, SetPriorityClass,
    SetProcessInformation,
};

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

/// The window would close before anybody can read the error.
pub fn wait_for_key() {
    let Ok(input) = (unsafe { GetStdHandle(STD_INPUT_HANDLE) }) else { return };
    let mut mode = CONSOLE_MODE::default();
    if unsafe { GetConsoleMode(input, &mut mode) }.is_err() {
        return; // not a console
    }
    info!("Press any key to exit...");
    let mut records = [INPUT_RECORD::default()];
    let mut count = 0;
    while unsafe { ReadConsoleInputW(input, &mut records, &mut count) }.is_ok() {
        if u32::from(records[0].EventType) == KEY_EVENT && unsafe { records[0].Event.KeyEvent }.bKeyDown.as_bool() {
            return;
        }
    }
}
