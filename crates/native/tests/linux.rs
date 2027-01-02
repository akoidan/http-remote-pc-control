#![cfg(target_os = "linux")]

//! They need an X server and a window manager. Without a desktop:
//! `xvfb-run sh -c "openbox & sleep 1; setxkbmap us,de; cargo test -p native"`

use std::time::Duration;

use native::{Bounds, MouseButton, MousePosition, NativeModule, ScrollDirection, WindowAction, create};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, KeyButMask, PropMode, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

const TITLE: &str = "Test window, long title: ї 😀";

struct TestWindow {
    connection: RustConnection,
    window: Window,
}

impl TestWindow {
    fn new() -> Self {
        let (connection, screen) = x11rb::connect(None).unwrap();
        let screen = &connection.setup().roots[screen];
        let window = connection.generate_id().unwrap();
        let events = EventMask::KEY_PRESS | EventMask::BUTTON_PRESS;
        let aux = CreateWindowAux::new().background_pixel(screen.white_pixel).event_mask(events);
        connection
            .create_window(0, window, screen.root, 100, 100, 300, 200, 0, WindowClass::INPUT_OUTPUT, 0, &aux)
            .unwrap();
        let atom = |name: &str| connection.intern_atom(false, name.as_bytes()).unwrap().reply().unwrap().atom;
        let (name, utf8, pid) = (atom("_NET_WM_NAME"), atom("UTF8_STRING"), atom("_NET_WM_PID"));
        connection.change_property8(PropMode::REPLACE, window, name, utf8, TITLE.as_bytes()).unwrap();
        connection
            .change_property32(PropMode::REPLACE, window, pid, AtomEnum::CARDINAL, &[std::process::id()])
            .unwrap();
        connection.map_window(window).unwrap();
        connection.sync().unwrap();
        wait();
        Self { connection, window }
    }

    fn wid(&self) -> i64 {
        self.window.into()
    }

    /// Codes of pressed keys and whether Shift was held.
    fn pressed_keys(&self) -> Vec<(u8, bool)> {
        wait();
        let events = std::iter::from_fn(|| self.connection.poll_for_event().unwrap());
        events
            .filter_map(|event| match event {
                Event::KeyPress(key) => Some((key.detail, key.state.contains(KeyButMask::SHIFT))),
                _ => None,
            })
            .collect()
    }

    fn pressed_buttons(&self) -> Vec<u8> {
        wait();
        let events = std::iter::from_fn(|| self.connection.poll_for_event().unwrap());
        events.filter_map(|event| if let Event::ButtonPress(b) = event { Some(b.detail) } else { None }).collect()
    }
}

/// For the window manager.
fn wait() {
    std::thread::sleep(Duration::from_millis(300));
}

fn title(native: &dyn NativeModule, wid: i64) -> String {
    native.get_window_info(wid).unwrap().title
}

/// One test, because they'd take the focus from each other.
#[test]
fn everything_works_in_a_window() {
    let native = create().unwrap();
    let window = TestWindow::new();
    let own_pid = i64::from(std::process::id());

    let info = native.get_window_info(window.wid()).unwrap();
    assert_eq!((info.pid, info.opacity), (Some(own_pid), 1.0));
    assert!(info.path.unwrap().contains("linux"));
    assert_eq!(title(&*native, window.wid()), TITLE);
    assert_eq!(native.get_windows_by_process_id(own_pid).unwrap(), [window.wid()]);

    native.set_window_opacity(window.wid(), 0.0).unwrap();
    assert_eq!(native.get_window_info(window.wid()).unwrap().opacity, 0.0);
    let bounds = Bounds { x: 200, y: 150, width: 400, height: 250 };
    native.set_window_bounds(window.wid(), bounds).unwrap();
    wait();
    let changed = native.get_window_info(window.wid()).unwrap().bounds;
    assert_eq!((changed.width, changed.height), (400, 250));

    let other = TestWindow::new();
    for target in [&window, &other, &window] {
        native.set_window_active(target.wid()).unwrap();
        wait();
        assert_eq!(native.get_window_active_id().unwrap(), target.wid());
    }

    // key codes of a usual keyboard
    window.pressed_keys();
    for key in ["f5", "'", "page_up"] {
        native.key_tap(key).unwrap();
    }
    assert_eq!(window.pressed_keys(), [(71, false), (48, false), (112, false)]);
    native.type_string("aB'\":").unwrap();
    let shift = (50, false);
    assert_eq!(
        window.pressed_keys(),
        [(38, false), shift, (56, true), (48, false), shift, (48, true), shift, (47, true)]
    );
    assert!(native.type_string("aé").unwrap_err().to_string().contains('é'));
    assert_eq!(window.pressed_keys(), []);

    // z and y are swapped on a German keyboard
    if native.set_keyboard_layout("de").is_ok() {
        native.type_string("z").unwrap();
        assert_eq!(window.pressed_keys(), [(29, false)]);
        native.set_keyboard_layout("us").unwrap();
        native.type_string("z").unwrap();
        assert_eq!(window.pressed_keys(), [(52, false)]);
    }

    let inside = native.get_window_info(window.wid()).unwrap().bounds;
    let position = MousePosition { x: inside.x + 50, y: inside.y + 50 };
    native.set_mouse_position(position).unwrap();
    assert_eq!(native.get_mouse_position().unwrap(), position);
    window.pressed_buttons();
    for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
        native.set_mouse_button_to_state(button, true).unwrap();
        native.set_mouse_button_to_state(button, false).unwrap();
    }
    assert_eq!(window.pressed_buttons(), [1, 2, 3]);
    native.scroll(ScrollDirection::Down, 2).unwrap();
    for direction in [ScrollDirection::Up, ScrollDirection::Left, ScrollDirection::Right] {
        native.scroll(direction, 1).unwrap();
    }
    assert_eq!(window.pressed_buttons(), [5, 5, 4, 6, 7]);

    // the window is white
    let image = native.capture_window(window.wid()).unwrap();
    assert_eq!((image.width, image.height), (inside.width as u32, inside.height as u32));
    assert!(image.rgb.iter().all(|&color| color == 255));
    let image = native.capture_screen(Bounds { x: inside.x + 1, y: inside.y + 1, width: 20, height: 10 }).unwrap();
    assert_eq!(image.rgb, [255; 600]);

    native.set_clipboard("Тест ї 😀").unwrap();
    assert_eq!(native.get_clipboard().unwrap(), "Тест ї 😀");

    native.set_window_state(window.wid(), WindowAction::Hide).unwrap();
    assert!(native.capture_window(window.wid()).unwrap_err().to_string().contains("minimized or hidden"));
    native.set_window_state(window.wid(), WindowAction::Show).unwrap();
}

#[test]
fn unknown_ids_are_errors() {
    let native = create().unwrap();
    let error = |result: anyhow::Result<()>| result.unwrap_err().to_string();
    assert_eq!(error(native.get_window_info(5).map(drop)), "Window with current id not found");
    assert_eq!(error(native.set_window_active(-5)), "Window with current id not found");
    assert_eq!(error(native.set_window_opacity(5, 1.0)), "Window with current id not found");
    assert_eq!(error(native.get_process_info(-1).map(drop)), "Invalid pid");
    assert_eq!(error(native.get_monitors().map(drop)), "Unsupported method getMonitors on platform linux");
    assert!(native.get_monitor_info(1).unwrap().bounds.width > 0);
    assert!(native.capture_window(5).is_err());
    let layout = native.set_keyboard_layout("nope").unwrap_err().to_string();
    assert!(layout.starts_with("Layout 'nope' not found. Available layouts: "), "{layout}");
}
