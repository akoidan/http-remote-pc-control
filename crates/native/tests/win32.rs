#![cfg(windows)]
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::time::{Duration, Instant};

use native::{
    Bounds, MousePosition, NativeModule, WindowAction, create, find_pid_by_name, kill_by_name, kill_by_pid,
    program_text,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// A text field without a frame, it doesn't take the focus by itself.
struct TestWindow(HWND);

impl TestWindow {
    fn new() -> Self {
        let style = WS_POPUP | WS_VISIBLE;
        let (class, title) = (w!("EDIT"), w!(""));
        let window = unsafe {
            CreateWindowExW(WS_EX_NOACTIVATE, class, title, style, 100, 100, 300, 200, None, None, None, None)
        };
        Self(window.unwrap())
    }

    fn wid(&self) -> i64 {
        self.0.0 as i64
    }

    /// Handles messages for a while, returns scan codes of pressed keys with 0x100 for extended ones.
    fn pump(&self) -> Vec<u32> {
        let mut keys = Vec::new();
        let end = Instant::now() + Duration::from_millis(150);
        while Instant::now() < end {
            let mut message = MSG::default();
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                if [WM_KEYDOWN, WM_SYSKEYDOWN].contains(&message.message) {
                    keys.push((message.lParam.0 >> 16) as u32 & 0x1ff);
                }
                unsafe {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        keys
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

fn own_pid() -> i64 {
    std::process::id().into()
}

#[test]
fn windows_can_be_changed() {
    let native = create().unwrap();
    let window = TestWindow::new();
    let info = native.get_window_info(window.wid()).unwrap();
    assert_eq!((info.pid, info.opacity), (Some(own_pid()), 1.0));
    assert!(info.path.unwrap().ends_with(".exe"));
    assert!(native.get_windows_by_process_id(own_pid()).unwrap().contains(&window.wid()));

    let bounds = Bounds { x: -20, y: 150, width: 400, height: 250 };
    native.set_window_bounds(window.wid(), bounds).unwrap();
    assert_eq!(native.get_window_info(window.wid()).unwrap().bounds, bounds);
    assert!(native.set_window_bounds(window.wid(), Bounds { width: 0, ..bounds }).is_err());

    for opacity in [0.0, 0.6, 1.0] {
        native.set_window_opacity(window.wid(), opacity).unwrap();
        assert_eq!(native.get_window_info(window.wid()).unwrap().opacity, opacity);
    }
    native.set_window_state(window.wid(), WindowAction::Hide).unwrap();
    assert!(!unsafe { IsWindowVisible(window.0) }.as_bool());
    // was an error for a window that's already hidden
    native.set_window_state(window.wid(), WindowAction::Hide).unwrap();
}

#[test]
fn screens_and_windows_are_captured() {
    let native = create().unwrap();
    let main = native.get_monitor_info(native.get_main_monitor().unwrap()).unwrap();
    assert!(main.is_primary);
    let Bounds { x, y, width, height } = main.bounds;
    let image = native.capture_screen(Bounds { x: x + 10, y: y + 20, width: width - 10, height: 30 }).unwrap();
    assert_eq!((image.width, image.height, image.rgb.len()), (width as u32 - 10, 30, (width as usize - 10) * 30 * 3));
    assert!(height > 50);

    let window = TestWindow::new();
    window.pump();
    let image = native.capture_window(window.wid()).unwrap();
    assert_eq!((image.width, image.height), (300, 200));
    // the middle of an empty text field
    assert_eq!(image.crop(Bounds { x: 150, y: 100, width: 1, height: 1 }).rgb, [255, 255, 255]);
    native.set_window_state(window.wid(), WindowAction::Minimize).unwrap();
    let error = native.capture_window(window.wid()).unwrap_err().to_string();
    assert!(error.contains("minimized"), "{error}");
}

#[test]
fn old_encodings_are_read() {
    assert_eq!(program_text("Тест ї".as_bytes()), "Тест ї");
    assert!(program_text(b"a\xffb").starts_with('a'));
}

#[test]
#[ignore = "replaces what you have copied"]
fn the_clipboard_keeps_text() {
    let native = create().unwrap();
    let before = native.get_clipboard().unwrap();
    native.set_clipboard("Тест ї 😀\nline").unwrap();
    assert_eq!(native.get_clipboard().unwrap(), "Тест ї 😀\nline");
    native.set_clipboard(&before).unwrap();
}

#[test]
fn unknown_ids_are_errors() {
    let native = create().unwrap();
    assert!(native.capture_window(5).unwrap_err().to_string().contains("Window with current id not found"));
    let error = |result: anyhow::Result<()>| result.unwrap_err().to_string();
    assert_eq!(error(native.get_window_info(5).map(drop)), "Window with current id not found");
    assert_eq!(error(native.set_window_active(5)), "Window with current id not found");
    assert_eq!(error(native.set_window_opacity(5, 1.0)), "Invalid window handle");
    assert_eq!(error(native.get_monitor_info(5).map(drop)), "Monitor not found");
    assert_eq!(error(native.get_process_info(3).map(drop)), "OpenProcess failed err=87");
    assert_eq!(error(native.get_process_info(-5).map(drop)), "Wrong process id -5");
}

#[test]
fn monitors_are_listed() {
    let native = create().unwrap();
    let monitors = native.get_monitors().unwrap();
    let infos: Vec<_> = monitors.iter().map(|mid| native.get_monitor_info(*mid).unwrap()).collect();
    assert_eq!(infos.iter().filter(|info| info.is_primary).count(), 1);
    assert!(infos.iter().all(|info| info.scale >= 1.0 && info.bounds.width >= info.work_area.width));
}

#[test]
fn processes_are_found_and_killed() {
    let native = create().unwrap();
    let info = native.get_process_info(own_pid()).unwrap();
    assert!(info.thread_count > 0 && info.memory.working_set_size > 0 && info.times.creation_time > 0);

    // copies with an own name, so nothing else can be killed
    let temp = tempfile::tempdir().unwrap();
    let start = |name: &str| {
        let path = temp.path().join(name);
        if !path.exists() {
            std::fs::copy("C:\\Windows\\System32\\PING.EXE", &path).unwrap();
        }
        let mut command = std::process::Command::new(path);
        command.args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap()
    };
    let mut children = [start("hrpc b.exe"), start("hrpc a.exe"), start("hrpc a.exe")];
    let ids = children.each_ref().map(|child| i64::from(child.id()));
    let expected = [ids[1].min(ids[2]), ids[1].max(ids[2]), ids[0]];
    assert_eq!(find_pid_by_name("HRPC").unwrap(), expected);
    assert_eq!(find_pid_by_name("hrpc a.exe").unwrap(), [0; 0]);
    assert_eq!(kill_by_name("hrpc a").unwrap(), 0);
    assert_eq!(kill_by_name("HRPC A.exe").unwrap(), 2);
    assert_eq!(kill_by_pid(ids[0]).unwrap(), 1);
    for child in &mut children {
        assert_eq!(child.wait().unwrap().code(), Some(1));
    }
    drop(children);
    assert_eq!(kill_by_pid(-5).unwrap(), 0);
    assert_eq!(kill_by_pid(3).unwrap(), 0);
}

#[test]
#[ignore = "takes the focus and presses real keys"]
fn keys_reach_the_focused_window() {
    let native = create().unwrap();
    let window = TestWindow::new();
    let before = native.get_window_active_id().unwrap();
    let check_focus = |native: &dyn NativeModule| {
        assert_eq!(native.get_window_active_id().unwrap(), window.wid(), "another window is active, stopping");
    };
    native.set_window_active(window.wid()).unwrap();
    let _ = unsafe { SetFocus(Some(window.0)) };
    window.pump();

    check_focus(&*native);
    for key in ["f5", "page_up", "numpad_9", "right_control"] {
        native.key_tap(key).unwrap();
    }
    assert_eq!(window.pump(), [0x3f, 0x149, 0x49, 0x11d]);
    // from numpad_9
    assert_eq!(native.get_window_info(window.wid()).unwrap().title, "9");
    unsafe { SetWindowTextW(window.0, w!("")) }.unwrap();

    check_focus(&*native);
    native.type_string("Hi, (ok)? 😀").unwrap();
    window.pump();
    assert_eq!(native.get_window_info(window.wid()).unwrap().title, "Hi, (ok)? 😀");

    check_focus(&*native);
    native.key_toggle("shift", true).unwrap();
    native.key_tap("a").unwrap();
    native.key_toggle("shift", false).unwrap();
    native.key_tap("a").unwrap();
    window.pump();
    assert!(native.get_window_info(window.wid()).unwrap().title.ends_with("Aa"));

    let mouse = native.get_mouse_position().unwrap();
    native.set_mouse_position(MousePosition { x: -50, y: 200 }).unwrap();
    window.pump();
    let moved = native.get_mouse_position().unwrap();
    native.set_mouse_position(mouse).unwrap();
    assert_eq!(moved.x, 0);
    let _ = unsafe { SetForegroundWindow(HWND(before as *mut c_void)) };
}
