//! Opens windows, takes the focus, presses keys and moves the mouse in them. Don't use the Mac for these seconds.
//! The terminal needs the Accessibility permission, without it nothing is tested.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    // from `cargo test -- --list`
    if !std::env::args().any(|argument| argument == "--list") {
        macos::run();
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
mod macos {
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use native::{Bounds, MouseButton, MousePosition, NativeModule, ScrollDirection, WindowAction, create};
    use objc2::rc::Retained;
    use objc2::{MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEvent, NSEventMask, NSEventType,
        NSTextView, NSWindow, NSWindowStyleMask,
    };
    use objc2_application_services::AXIsProcessTrusted;
    use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGPreflightScreenCaptureAccess};
    use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSSize, NSString};

    const TITLE: &str = "Test window, long title: ї 😀";

    /// Starts this program again, only to show the windows.
    const SHOW_WINDOWS: &str = "--show-windows";

    #[derive(Clone, Debug, PartialEq)]
    enum Event {
        /// Code and Shift, Control, Option, Command.
        Key(u16, [bool; 4]),
        /// Number of the button and 2 for a double click.
        Click(isize, isize),
        /// Lines up and left, negative for down and right.
        Scroll(i64, i64),
    }

    /// What the windows got so far.
    #[derive(Default)]
    struct Received {
        wids: Vec<i64>,
        text: String,
        events: Vec<Event>,
    }

    type Shared = Arc<Mutex<Received>>;

    /// Closes the windows also if the test fails.
    struct Windows(Child);

    impl Drop for Windows {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    pub fn run() {
        if std::env::args().any(|argument| argument == SHOW_WINDOWS) {
            return show_windows();
        }
        if !unsafe { AXIsProcessTrusted() } {
            println!("SKIPPED: there is no Accessibility permission, windows and keys are not tested");
            return;
        }
        native::run_app(|| {
            let result = std::panic::catch_unwind(|| {
                let program = std::env::current_exe().unwrap();
                let child = Command::new(program).arg(SHOW_WINDOWS).stdout(Stdio::piped()).spawn().unwrap();
                let mut windows = Windows(child);
                let shared = Shared::default();
                let output = BufReader::new(windows.0.stdout.take().unwrap());
                std::thread::spawn({
                    let shared = shared.clone();
                    move || output.lines().map_while(Result::ok).for_each(|line| read_line(&line, &shared))
                });
                until(2, || shared.lock().unwrap().wids.len());
                pause();
                everything_works(windows.0.id().into(), &shared);
            });
            if result.is_ok() {
                println!("everything works");
            }
            std::process::exit(if result.is_ok() { 0 } else { 101 });
        });
    }

    /// Written by `show_windows`.
    fn read_line(line: &str, shared: &Shared) {
        let (kind, rest) = line.split_once(' ').unwrap();
        let mut received = shared.lock().unwrap();
        let numbers = || rest.split(' ').map(|number| number.parse::<i64>().unwrap()).collect::<Vec<_>>();
        match kind {
            "windows" => received.wids = numbers(),
            "text" => received.text = rest.replace("<enter>", "\n"),
            "key" => {
                let numbers = numbers();
                let key = Event::Key(numbers[0] as u16, std::array::from_fn(|index| numbers[index + 1] == 1));
                received.events.push(key);
            }
            "click" => received.events.push(Event::Click(numbers()[0] as isize, numbers()[1] as isize)),
            "scroll" => received.events.push(Event::Scroll(numbers()[0], numbers()[1])),
            _ => panic!("{line}"),
        }
    }

    fn show_windows() {
        let mtm = MainThreadMarker::new().unwrap();
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        app.finishLaunching();
        let windows = [0.0, 1.0].map(|index| open_window(mtm, index));
        println!("windows {} {}", windows[0].0.windowNumber(), windows[1].0.windowNumber());
        let started = Instant::now();
        let mut text = String::new();
        // usually the test ends it earlier
        while started.elapsed() < Duration::from_secs(60) {
            let until = NSDate::dateWithTimeIntervalSinceNow(0.01);
            let mode = unsafe { NSDefaultRunLoopMode };
            if let Some(event) =
                app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&until), mode, true)
            {
                print_event(&event);
                app.sendEvent(&event);
            }
            let current = windows[0].1.string().to_string();
            if current != text {
                println!("text {}", current.replace('\n', "<enter>"));
                text = current;
            }
        }
    }

    fn open_window(mtm: MainThreadMarker, index: f64) -> (Retained<NSWindow>, Retained<NSTextView>) {
        let rect = |x, y, width, height| NSRect::new(NSPoint::new(x, y), NSSize::new(width, height));
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                rect(200.0 + index * 100.0, 300.0, 300.0, 200.0),
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        let text = NSTextView::initWithFrame(NSTextView::alloc(mtm), rect(0.0, 0.0, 300.0, 200.0));
        text.setAutomaticQuoteSubstitutionEnabled(false);
        text.setAutomaticDashSubstitutionEnabled(false);
        text.setAutomaticSpellingCorrectionEnabled(false);
        text.setAutomaticTextReplacementEnabled(false);
        text.setRichText(false);
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&NSString::from_str(TITLE));
        window.setContentView(Some(&text));
        window.makeFirstResponder(Some(&text));
        window.orderFrontRegardless();
        (window, text)
    }

    fn print_event(event: &NSEvent) {
        match event.r#type() {
            NSEventType::KeyDown => {
                let flags = event.modifierFlags().bits();
                let held = [17, 18, 19, 20].map(|bit| ((flags >> bit) & 1).to_string());
                println!("key {} {}", event.keyCode(), held.join(" "));
            }
            NSEventType::LeftMouseDown | NSEventType::RightMouseDown | NSEventType::OtherMouseDown => {
                println!("click {} {}", event.buttonNumber(), event.clickCount());
            }
            NSEventType::ScrollWheel => {
                println!("scroll {} {}", event.deltaY().round(), event.deltaX().round());
            }
            _ => {}
        }
    }

    /// Waits up to 3 seconds.
    fn until<T: PartialEq + std::fmt::Debug>(expected: T, current: impl Fn() -> T) {
        let started = Instant::now();
        while current() != expected && started.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(current(), expected);
    }

    fn pause() {
        std::thread::sleep(Duration::from_millis(300));
    }

    fn everything_works(pid: i64, shared: &Shared) {
        let native = create().unwrap();
        let native = &*native;
        let wids = shared.lock().unwrap().wids.clone();
        let (window, other) = (wids[0], wids[1]);
        let (mouse, front) = (native.get_mouse_position().unwrap(), native.get_window_active_id());
        unknown_ids(native);
        windows(native, pid, window, other);
        keys(native, window, shared);
        mouse_buttons(native, window, shared);
        wheel(native, window, shared);
        clipboard(native);
        screenshots(native, window);
        if let Ok(front) = front {
            let _ = native.set_window_active(front);
        }
        native.set_mouse_position(mouse).unwrap();
        // nothing stays pressed on this Mac: Shift, Control, Option, Command and Fn
        let held = || CGEventSource::flags_state(CGEventSourceStateID::HIDSystemState).bits() & 0x9e_0000;
        until(0, held);
    }

    fn unknown_ids(native: &dyn NativeModule) {
        let error = |result: anyhow::Result<()>| result.unwrap_err().to_string();
        assert_eq!(error(native.get_window_info(999_999_999).map(drop)), "Window with current id not found");
        assert_eq!(error(native.set_window_active(-5)), "Window with current id not found");
        assert_eq!(error(native.set_window_opacity(0, 1.0)), "Window with current id not found");
        assert_eq!(error(native.get_process_info(-1).map(drop)), "Invalid pid");
        assert_eq!(error(native.get_monitor_info(-1).map(drop)), "Monitor with current id not found");
        let layout = error(native.set_keyboard_layout("nope"));
        assert!(layout.starts_with("Layout 'nope' not found. Available layouts: "), "{layout}");
        let key = error(native.key_tap("scroll_lock"));
        assert_eq!(key, "macOS doesn't have a code for the key scroll_lock");
    }

    fn windows(native: &dyn NativeModule, pid: i64, window: i64, other: i64) {
        let info = native.get_window_info(window).unwrap();
        assert_eq!((info.pid, info.opacity, info.title.as_str()), (Some(pid), 1.0, TITLE));
        assert!(info.path.unwrap().contains("macos"));
        let mut own = native.get_windows_by_process_id(pid).unwrap();
        own.sort_unstable();
        assert_eq!(own, [window, other]);
        // not an app
        assert_eq!(native.get_windows_by_process_id(1).unwrap(), [0; 0]);

        for target in [window, other, window] {
            native.set_window_active(target).unwrap();
            assert_eq!(native.get_window_active_id().unwrap(), target);
        }
        let bounds = || native.get_window_info(window).unwrap().bounds;
        let wanted = Bounds { x: 220, y: 150, width: 400, height: 250 };
        native.set_window_bounds(window, wanted).unwrap();
        until(wanted, bounds);

        let monitors = native.get_monitors().unwrap();
        let monitors = monitors.iter().map(|&mid| native.get_monitor_info(mid).unwrap()).collect::<Vec<_>>();
        let main = monitors.iter().find(|monitor| monitor.is_primary).unwrap();
        assert!(main.work_area.height < main.bounds.height && main.work_area.y > 0, "{main:?}");
        native.set_window_state(window, WindowAction::Maximize).unwrap();
        // macOS can make it a bit smaller
        let fits = || {
            let (now, area) = (bounds(), main.work_area);
            let missing = (area.width - now.width, area.height - now.height);
            (now.x, now.y) == (area.x, area.y) && (0..=1).contains(&missing.0) && (0..=1).contains(&missing.1)
        };
        until(true, fits);
        println!("maximized to {:?} in {:?}", bounds(), main.work_area);
        native.set_window_state(window, WindowAction::Restore).unwrap();
        until(wanted, bounds);

        native.set_window_state(window, WindowAction::Minimize).unwrap();
        pause();
        pause();
        assert_ne!(native.get_window_active_id().ok(), Some(window));
        // also brings it back
        native.set_window_active(window).unwrap();
        pause();
        native.set_window_state(window, WindowAction::Hide).unwrap();
        pause();
        native.set_window_state(window, WindowAction::Show).unwrap();
        native.set_window_active(window).unwrap();
        let opacity = native.set_window_opacity(window, 0.5).unwrap_err().to_string();
        assert_eq!(opacity, "Unsupported method setWindowOpacity on platform macos");
    }

    fn keys(native: &dyn NativeModule, window: i64, shared: &Shared) {
        let text = || shared.lock().unwrap().text.clone();
        let clear = || {
            // Command + A, backspace
            native.key_toggle("cmd", true).unwrap();
            native.key_tap("a").unwrap();
            native.key_toggle("cmd", false).unwrap();
            // there's no menu in this app that would know Command + A
            for _ in 0..text().chars().count() {
                native.key_tap("backspace").unwrap();
            }
            until(String::new(), text);
            shared.lock().unwrap().events.clear();
        };
        native.set_window_active(window).unwrap();
        for expected in ["aB'\":/?~", "ї é ß 你好 😀", "two\n\tlines"] {
            native.type_string(expected).unwrap();
            until(expected.to_owned(), text);
            clear();
        }
        let long = "The quick brown fox jumps over the lazy dog. ".repeat(10);
        native.type_string(&long).unwrap();
        until(long, text);
        clear();

        let events = || shared.lock().unwrap().events.clone();
        // F5 would suggest words
        native.key_tap("f6").unwrap();
        native.key_toggle("control", true).unwrap();
        native.key_toggle("right_shift", true).unwrap();
        native.key_tap("page_up").unwrap();
        native.key_toggle("right_shift", false).unwrap();
        native.key_toggle("control", false).unwrap();
        native.key_tap("left").unwrap();
        native.key_tap("numpad_7").unwrap();
        let none = [false; 4];
        let expected = [
            Event::Key(0x61, none),
            Event::Key(0x74, [true, true, false, false]),
            Event::Key(0x7b, none),
            Event::Key(0x59, none),
        ];
        // some of them may be taken by the system
        until(expected.last().cloned(), || events().last().cloned());
        assert_eq!(events(), expected);
        clear();

        // only if it's turned on in System Settings
        if native.set_keyboard_layout("ru").is_ok() {
            pause();
            native.key_tap("a").unwrap();
            until("ф".to_owned(), text);
            native.type_string("z я").unwrap();
            until("фz я".to_owned(), text);
            native.set_keyboard_layout("us").unwrap();
            pause();
            native.key_tap("a").unwrap();
            until("фz яa".to_owned(), text);
            clear();
        } else {
            println!("There is no Russian layout, switching isn't tested");
        }
    }

    fn mouse_buttons(native: &dyn NativeModule, window: i64, shared: &Shared) {
        native.set_window_active(window).unwrap();
        let bounds = native.get_window_info(window).unwrap().bounds;
        let position = MousePosition { x: bounds.x + 100, y: bounds.y + 100 };
        native.set_mouse_position(position).unwrap();
        assert_eq!(native.get_mouse_position().unwrap(), position);
        let click = |button| {
            native.set_mouse_button_to_state(button, true).unwrap();
            native.set_mouse_button_to_state(button, false).unwrap();
        };
        let events = || shared.lock().unwrap().events.clone();
        shared.lock().unwrap().events.clear();
        click(MouseButton::Left);
        click(MouseButton::Left);
        click(MouseButton::Middle);
        until(vec![Event::Click(0, 1), Event::Click(0, 2), Event::Click(2, 1)], events);

        // drags the window by its title
        let title = MousePosition { x: bounds.x + 200, y: bounds.y + 10 };
        native.set_mouse_position(title).unwrap();
        std::thread::sleep(Duration::from_millis(600));
        native.set_mouse_button_to_state(MouseButton::Left, true).unwrap();
        for step in 1..=10 {
            native.set_mouse_position(MousePosition { x: title.x + step * 5, y: title.y + step * 3 }).unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
        native.set_mouse_button_to_state(MouseButton::Left, false).unwrap();
        until(Bounds { x: bounds.x + 50, y: bounds.y + 30, ..bounds }, || {
            native.get_window_info(window).unwrap().bounds
        });
        native.set_mouse_position(MousePosition { x: -5000, y: 100 }).unwrap();
        let mouse = native.get_mouse_position().unwrap();
        let monitors = native.get_monitors().unwrap();
        let mut bounds = monitors.iter().map(|&mid| native.get_monitor_info(mid).unwrap().bounds);
        assert!(bounds.any(|b| (b.x..b.x + b.width).contains(&mouse.x) && (b.y..b.y + b.height).contains(&mouse.y)));
    }

    fn wheel(native: &dyn NativeModule, window: i64, shared: &Shared) {
        native.set_window_active(window).unwrap();
        let bounds = native.get_window_info(window).unwrap().bounds;
        native.set_mouse_position(MousePosition { x: bounds.x + 100, y: bounds.y + 100 }).unwrap();
        for (direction, steps, expected) in [
            (ScrollDirection::Down, 1, (-3, 0)),
            (ScrollDirection::Down, 10, (-30, 0)),
            (ScrollDirection::Up, 2, (6, 0)),
            (ScrollDirection::Left, 1, (0, 3)),
            (ScrollDirection::Right, 2, (0, -6)),
        ] {
            shared.lock().unwrap().events.clear();
            native.scroll(direction, steps).unwrap();
            // macOS joins events that come fast
            until(expected, || {
                shared.lock().unwrap().events.iter().fold((0, 0), |sum, event| match event {
                    Event::Scroll(y, x) => (sum.0 + y, sum.1 + x),
                    _ => sum,
                })
            });
        }
    }

    fn clipboard(native: &dyn NativeModule) {
        let before = native.get_clipboard().unwrap();
        if before.is_empty() && std::env::var_os("CI").is_none() {
            println!("The clipboard isn't tested, it may have something that isn't text");
            return;
        }
        let text = "Тест ї 😀\nline";
        native.set_clipboard(text).unwrap();
        let after = native.get_clipboard().unwrap();
        native.set_clipboard(&before).unwrap();
        assert_eq!(after, text);
    }

    fn screenshots(native: &dyn NativeModule, window: i64) {
        // asking for a screenshot would show the system dialog
        if !CGPreflightScreenCaptureAccess() {
            println!("SKIPPED: there is no Screen Recording permission, screenshots are not tested");
            return;
        }
        let inside = Bounds { x: 220, y: 150, width: 400, height: 250 };
        native.set_window_bounds(window, inside).unwrap();
        native.set_window_active(window).unwrap();
        pause();
        let image = native.capture_window(window).unwrap();
        assert_eq!((image.width, image.height), (400, 250));
        // the text field is black in the dark mode, the title above it is never the same as the field
        let pixel = |x, y| image.crop(Bounds { x, y, width: 1, height: 1 }).rgb;
        assert_eq!(pixel(200, 120), pixel(200, 240));
        assert_ne!(pixel(200, 120), pixel(300, 5));
        // the same place of the whole screen
        let screen = native.capture_screen(Bounds { x: 420, y: 270, width: 20, height: 10 }).unwrap();
        assert_eq!((screen.width, screen.height), (20, 10));
        assert_eq!(screen.rgb[..3], pixel(200, 120));
        println!("screenshots work");
    }
}
