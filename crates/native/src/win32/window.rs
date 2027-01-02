use std::ffi::c_void;
use std::thread::sleep;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use tracing::info;
use windows::Win32::Foundation::{COLORREF, GetLastError, HWND, LPARAM, RECT, SetLastError, WIN32_ERROR};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    KEYBDINPUT, KEYEVENTF_KEYUP, MOD_NOREPEAT, MOUSE_EVENT_FLAGS, RegisterHotKey, UnregisterHotKey, VK_F24,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::BOOL;

use super::keyboard::keyboard_input;
use super::module::Win32;
use super::mouse::mouse_input;
use super::process::{open_process, process_path};
use super::{failed, send_input};
use crate::{Bounds, WindowAction, WindowInfo, WindowNative};

/// Returns whether it worked.
type Focus = fn(HWND) -> bool;

impl WindowNative for Win32 {
    fn set_window_active(&self, wid: i64) -> Result<()> {
        let window = find_window(wid).context("Window with current id not found")?;
        if unsafe { GetForegroundWindow() } == window || set_foreground(window) {
            return Ok(());
        }
        // Windows only lets a background process change the foreground window under certain conditions, which stop
        // being met once the user interacts with another application. Try to regain them.
        let ways: [(&str, Focus); 3] = [
            ("empty input", focus_via_empty_input),
            ("hotkey", focus_via_hotkey),
            ("attached input", focus_via_attached_input),
        ];
        for (name, focus) in ways {
            if focus(window) {
                info!("Foreground lock bypassed with {name}");
                return Ok(());
            }
        }
        let mut lock_timeout = 0_u32;
        let pointer = (&raw mut lock_timeout).cast::<c_void>();
        let no_flags = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
        let _ = unsafe { SystemParametersInfoW(SPI_GETFOREGROUNDLOCKTIMEOUT, 0, Some(pointer), no_flags) };
        bail!(
            "SetForegroundWindow blocked by windows, active window pid={} ForegroundLockTimeout={lock_timeout}. If the \
             active window runs as Administrator, http-remote-pc-control must run as Administrator too",
            process_of(unsafe { GetForegroundWindow() }).unwrap_or(0)
        );
    }

    fn get_window_active_id(&self) -> Result<i64> {
        Ok(unsafe { GetForegroundWindow() }.0 as i64)
    }

    fn get_windows_by_process_id(&self, pid: i64) -> Result<Vec<i64>> {
        open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION)
            .with_context(|| format!("Process ID {pid} does not exist"))?;
        let mut windows: Vec<HWND> = Vec::new();
        unsafe { EnumWindows(Some(add_window), LPARAM(&raw mut windows as isize)) }.map_err(failed("EnumWindows"))?;
        let own = windows.into_iter().filter(|window| process_of(*window).map(i64::from) == Some(pid));
        Ok(own.map(|window| window.0 as i64).collect())
    }

    fn set_window_state(&self, wid: i64, action: WindowAction) -> Result<()> {
        let window = find_window(wid)?;
        let command = match action {
            WindowAction::Show => SW_SHOW,
            WindowAction::Hide => SW_HIDE,
            WindowAction::Minimize => SW_MINIMIZE,
            WindowAction::Restore => SW_RESTORE,
            WindowAction::Maximize => SW_MAXIMIZE,
        };
        // the result only says whether it was visible before
        let _ = unsafe { ShowWindow(window, command) };
        Ok(())
    }

    fn get_window_info(&self, wid: i64) -> Result<WindowInfo> {
        let window = find_window(wid).context("Window with current id not found")?;
        let pid = process_of(window).context("Windows API failed to get window for current process id")?;
        let process = open_process(pid.into(), PROCESS_QUERY_LIMITED_INFORMATION)?;
        let mut rect = RECT::default();
        unsafe { GetWindowRect(window, &mut rect) }.map_err(failed("GetWindowRect"))?;
        Ok(WindowInfo {
            wid,
            pid: Some(pid.into()),
            path: Some(process_path(&process)?),
            bounds: rect.into(),
            opacity: opacity(window),
            title: title(window),
            parent_wid: unsafe { GetWindowLongPtrW(window, GWLP_HWNDPARENT) } as i64,
        })
    }

    fn set_window_bounds(&self, wid: i64, bounds: Bounds) -> Result<()> {
        let window = find_window(wid)?;
        let Bounds { x, y, width, height } = bounds;
        ensure!(width > 0 && height > 0, "Invalid window dimensions");
        unsafe { MoveWindow(window, x, y, width, height, true) }.context("Failed to set window bounds")
    }

    fn set_window_opacity(&self, wid: i64, opacity: f64) -> Result<()> {
        let window = find_window(wid)?;
        ensure!((0.0..=1.0).contains(&opacity), "Opacity must be between 0 and 1");
        unsafe {
            let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
            if style & WS_EX_LAYERED.0 as isize == 0 {
                // it returns the old style, and 0 can be one
                SetLastError(WIN32_ERROR(0));
                if SetWindowLongPtrW(window, GWL_EXSTYLE, style | WS_EX_LAYERED.0 as isize) == 0 {
                    let error = GetLastError();
                    ensure!(error.0 == 0, "Failed to toggle window transparency setting err={}", error.0);
                }
            }
            SetLayeredWindowAttributes(window, COLORREF(0), (opacity * 255.0) as u8, LWA_ALPHA)
                .map_err(failed("SetLayeredWindowAttributes"))
        }
    }
}

pub fn find_window(wid: i64) -> Result<HWND> {
    let window = HWND(wid as *mut c_void);
    ensure!(unsafe { IsWindow(Some(window)) }.as_bool(), "Invalid window handle");
    Ok(window)
}

fn process_of(window: HWND) -> Option<u32> {
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    (thread != 0).then_some(pid)
}

unsafe extern "system" fn add_window(window: HWND, list: LPARAM) -> BOOL {
    // SAFETY: `get_windows_by_process_id` passes its list and waits
    unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(window);
    true.into()
}

fn title(window: HWND) -> String {
    let mut text = vec![0; unsafe { GetWindowTextLengthW(window) } as usize + 1];
    let length = unsafe { GetWindowTextW(window, &mut text) };
    String::from_utf16_lossy(&text[..length as usize])
}

/// 1 unless somebody has set it.
fn opacity(window: HWND) -> f64 {
    let mut alpha = 0;
    let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
    let result = unsafe { GetLayeredWindowAttributes(window, None, Some(&mut alpha), Some(&mut flags)) };
    if result.is_ok() && flags.contains(LWA_ALPHA) { f64::from(alpha) / 255.0 } else { 1.0 }
}

fn set_foreground(window: HWND) -> bool {
    unsafe { SetForegroundWindow(window) }.as_bool()
}

/// Any input sent by this process can count as "the last input event", which is one of the conditions that allow
/// `SetForegroundWindow`. An empty mouse event doesn't move or click anything.
fn focus_via_empty_input(window: HWND) -> bool {
    send_input(&[mouse_input(0, 0, MOUSE_EVENT_FLAGS(0))]) && set_foreground(window)
}

/// Windows lets the thread that receives a hotkey take the foreground, so press our own one. The system consumes it, so
/// the key press doesn't reach the active application.
fn focus_via_hotkey(window: HWND) -> bool {
    const ID: i32 = 0x5150;
    const TIMEOUT: Duration = Duration::from_millis(200);
    if unsafe { RegisterHotKey(None, ID, MOD_NOREPEAT, VK_F24.0.into()) }.is_err() {
        return false;
    }
    let press = KEYBDINPUT { wVk: VK_F24, ..Default::default() };
    let mut received = false;
    if send_input(&[keyboard_input(press), keyboard_input(KEYBDINPUT { dwFlags: KEYEVENTF_KEYUP, ..press })]) {
        let deadline = Instant::now() + TIMEOUT;
        let mut message = MSG::default();
        loop {
            received = unsafe { PeekMessageW(&mut message, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE) }.as_bool();
            if received || Instant::now() >= deadline {
                break;
            }
            sleep(Duration::from_millis(1));
        }
    }
    let focused = received && set_foreground(window);
    let _ = unsafe { UnregisterHotKey(None, ID) };
    focused
}

/// Shares the input queue with the active window, so this thread is treated as the foreground one.
fn focus_via_attached_input(window: HWND) -> bool {
    let active = unsafe { GetForegroundWindow() };
    // attaching to a thread that hangs would freeze this one as well
    if active.is_invalid() || unsafe { IsHungAppWindow(active) }.as_bool() {
        return false;
    }
    unsafe {
        let (current, foreground) = (GetCurrentThreadId(), GetWindowThreadProcessId(active, None));
        if !AttachThreadInput(current, foreground, true).as_bool() {
            return false;
        }
        let focused = set_foreground(window);
        let _ = AttachThreadInput(current, foreground, false);
        focused
    }
}
