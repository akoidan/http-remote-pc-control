//! Sends the requests that the Node.js version answered (`recorded.json`), and compares answers and native calls.

use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Result, bail, ensure};
use api::{CreateProcessResponse, ExecuteService, LaunchExeRequest, NativeThread, Switches};
use axum::body::{Body, to_bytes};
use axum::http::Request;
use native::*;
use serde_json::{Value, json};
use tower::ServiceExt;

mod paired;

/// Answers the same as the fake module of the script, and remembers the calls.
#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Vec<Value>>>);

impl Fake {
    fn call(&self, call: Value) -> Result<()> {
        self.0.lock().unwrap().push(call);
        Ok(())
    }
}

const BOUNDS: Bounds = Bounds { x: 0, y: 0, width: 800, height: 600 };

fn check_window(wid: i64) -> Result<()> {
    ensure!(wid != 999, "Window with current id not found");
    Ok(())
}

impl KeyboardNative for Fake {
    fn type_string(&self, text: &str) -> Result<()> {
        self.call(json!(["typeString", text]))
    }

    fn key_tap(&self, key: &str) -> Result<()> {
        ensure!(key != "fn", "Key fn has no code");
        self.call(json!(["keyTap", key, []]))
    }

    fn key_toggle(&self, key: &str, down: bool) -> Result<()> {
        ensure!(key != "fn", "Key fn has no code");
        self.call(json!(["keyToggle", key, [], down]))
    }

    fn set_keyboard_layout(&self, layout: &str) -> Result<()> {
        self.call(json!(["setKeyboardLayout", layout]))
    }
}

impl MouseNative for Fake {
    fn set_mouse_button_to_state(&self, button: MouseButton, down: bool) -> Result<()> {
        self.call(json!(["setMouseButtonToState", format!("{button:?}").to_uppercase(), down]))
    }

    fn set_mouse_position(&self, position: MousePosition) -> Result<()> {
        self.call(json!(["setMousePosition", {"x": position.x, "y": position.y}]))
    }

    fn get_mouse_position(&self) -> Result<MousePosition> {
        self.call(json!(["getMousePosition"]))?;
        Ok(MousePosition { x: 100, y: 200 })
    }

    fn scroll(&self, direction: ScrollDirection, steps: u32) -> Result<()> {
        self.call(json!(["scroll", format!("{direction:?}"), steps]))
    }
}

impl WindowNative for Fake {
    fn set_window_active(&self, wid: i64) -> Result<()> {
        self.call(json!(["setWindowActive", wid]))?;
        check_window(wid)
    }

    fn get_window_active_id(&self) -> Result<i64> {
        self.call(json!(["getWindowActiveId"]))?;
        Ok(123)
    }

    fn get_windows_by_process_id(&self, pid: i64) -> Result<Vec<i64>> {
        self.call(json!(["getWindowsByProcessId", pid]))?;
        Ok(vec![123, 456])
    }

    fn set_window_state(&self, wid: i64, action: WindowAction) -> Result<()> {
        self.call(json!(["setWindowState", wid, format!("{action:?}").to_lowercase()]))?;
        check_window(wid)
    }

    fn get_window_info(&self, wid: i64) -> Result<WindowInfo> {
        self.call(json!(["getWindowInfo", wid]))?;
        check_window(wid)?;
        Ok(WindowInfo {
            wid: 123,
            pid: Some(456),
            path: Some("C:\\l2.exe".to_owned()),
            bounds: BOUNDS,
            opacity: 1.0,
            title: "Тест".to_owned(),
            parent_wid: 0,
        })
    }

    fn set_window_bounds(&self, wid: i64, bounds: Bounds) -> Result<()> {
        let Bounds { x, y, width, height } = bounds;
        self.call(json!(["setWindowBounds", wid, {"x": x, "y": y, "width": width, "height": height}]))
    }

    fn set_window_opacity(&self, wid: i64, opacity: f64) -> Result<()> {
        self.call(json!(["setWindowOpacity", wid, opacity]))
    }
}

impl MonitorNative for Fake {
    fn get_monitors(&self) -> Result<Vec<i64>> {
        self.call(json!(["getMonitors"]))?;
        Ok(vec![65537, 65539])
    }

    fn get_monitor_info(&self, mid: i64) -> Result<MonitorInfo> {
        self.call(json!(["getMonitorInfo", mid]))?;
        ensure!(mid != 999, "Monitor not found");
        let work_area = Bounds { height: 560, ..BOUNDS };
        Ok(MonitorInfo { bounds: BOUNDS, work_area, scale: 1.25, is_primary: true })
    }

    fn get_main_monitor(&self) -> Result<i64> {
        Ok(65539)
    }
}

/// The color of a pixel is its position.
fn image(width: i32, height: i32) -> Image {
    let rgb = (0..height).flat_map(|y| (0..width).flat_map(move |x| [x as u8, y as u8, 9])).collect();
    Image { width: width as u32, height: height as u32, rgb }
}

impl ScreenNative for Fake {
    fn capture_screen(&self, area: Bounds) -> Result<Image> {
        self.call(json!(["captureScreen", area.x, area.y, area.width, area.height]))?;
        Ok(image(area.width, area.height))
    }

    fn capture_window(&self, wid: i64) -> Result<Image> {
        self.call(json!(["captureWindow", wid]))?;
        check_window(wid)?;
        Ok(image(40, 30))
    }
}

impl ClipboardNative for Fake {
    fn get_clipboard(&self) -> Result<String> {
        Ok("Тест\n".to_owned())
    }

    fn set_clipboard(&self, text: &str) -> Result<()> {
        self.call(json!(["setClipboard", text]))
    }
}

impl ProcessNative for Fake {
    fn get_process_info(&self, pid: i64) -> Result<ProcessInfo> {
        self.call(json!(["getProcessInfo", pid]))?;
        ensure!(pid != 999, "OpenProcess failed err=87");
        Ok(ProcessInfo {
            pid,
            parent_pid: 1,
            thread_count: 5,
            path: "C:\\l2.exe".to_owned(),
            is_elevated: false,
            memory: ProcessMemory {
                working_set_size: 1_000_000,
                peak_working_set_size: 2_000_000,
                private_usage: 500_000,
                page_file_usage: 750_000,
            },
            times: ProcessTimes { creation_time: 133_000_000_000_000_000, kernel_time: 1000, user_time: 2000 },
        })
    }
}

impl ExecuteService for Fake {
    fn launch_exe(
        &self,
        data: LaunchExeRequest,
    ) -> Pin<Box<dyn Future<Output = Result<CreateProcessResponse>> + Send>> {
        let mut call = json!(["launchExe", data]);
        // the old app didn't have it
        if !data.return_output {
            call[1].as_object_mut().unwrap().remove("returnOutput");
        }
        let _ = self.call(call);
        Box::pin(async move {
            if data.path == "missing" {
                bail!("Failed to start process: spawn missing ENOENT");
            }
            let result = CreateProcessResponse { pid: 77, ..Default::default() };
            if !data.return_output {
                return Ok(result);
            }
            Ok(CreateProcessResponse { exit_code: Some(3), output: Some("hi\n".to_owned()), ..result })
        })
    }

    fn kill_exe_by_name(&self, name: &str) -> Result<usize> {
        self.call(json!(["killExeByName", name]))?;
        Ok(usize::from(name != "nothing"))
    }

    fn kill_exe_by_pid(&self, pid: i64) -> Result<usize> {
        self.call(json!(["killExeByPid", pid]))?;
        Ok(usize::from(pid != 999))
    }

    fn find_pid_by_name(&self, name: &str) -> Result<Vec<i64>> {
        self.call(json!(["findPidByName", name]))?;
        Ok(if name == "nothing" { vec![] } else { vec![123, 456] })
    }
}

/// Sends one request, returns status, body and calls.
async fn send(method: &str, path: &str, content_type: Option<&str>, body: &str) -> (u16, Value, Value) {
    let (status, body, calls) = send_raw(method, path, content_type, body).await;
    let body = if body.is_empty() { json!("") } else { serde_json::from_slice(&body).unwrap() };
    (status, body, calls)
}

async fn send_raw(method: &str, path: &str, content_type: Option<&str>, body: &str) -> (u16, Vec<u8>, Value) {
    send_to(&Switches::default(), method, path, content_type, body).await
}

async fn send_to(
    switches: &Switches,
    method: &str,
    path: &str,
    content_type: Option<&str>,
    body: &str,
) -> (u16, Vec<u8>, Value) {
    let fake = Fake::default();
    let native = fake.clone();
    let native = NativeThread::start(|| Ok(Box::new(native))).unwrap();
    let mut request = Request::builder().method(method).uri(path);
    if let Some(content_type) = content_type.filter(|text| !text.is_empty()) {
        request = request.header("content-type", content_type);
    }
    let request = request.body(Body::from(body.to_owned())).unwrap();
    let response = paired::router(native, Arc::new(fake.clone()), switches).oneshot(request).await.unwrap();
    let status = response.status().as_u16();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let calls = fake.0.lock().unwrap().clone().into();
    (status, body.into(), calls)
}

/// Without a duration a key used to be released at once, now it's down for 50 ms.
fn without_taps(calls: &Value) -> Value {
    let calls = calls.as_array().unwrap().iter();
    let toggles = calls.flat_map(|call| match call[0].as_str() {
        Some("keyTap") => [true, false].map(|down| json!(["keyToggle", call[1], call[2], down])).to_vec(),
        _ => vec![call.clone()],
    });
    toggles.collect()
}

/// JavaScript has one type for numbers. Fractions of coordinates used to be cut off in C++, now before it.
fn normalize(value: &Value, cut_off: bool) -> Value {
    match value {
        Value::Number(number) => {
            let number = number.as_f64().unwrap();
            json!(if cut_off { number.trunc() } else { number })
        }
        Value::Array(items) => items.iter().map(|item| normalize(item, false)).collect(),
        Value::Object(fields) => {
            let coordinate = |name: &str| ["x", "y", "width", "height"].contains(&name);
            fields.iter().map(|(name, field)| (name.clone(), normalize(field, coordinate(name)))).collect()
        }
        _ => value.clone(),
    }
}

#[tokio::test(start_paused = true)]
async fn answers_are_the_same_as_before() {
    let recorded: Vec<Value> = serde_json::from_str(include_str!("recorded.json")).unwrap();
    let mut differences = Vec::new();
    for case in &recorded {
        let text = |name: &str| case[name].as_str().unwrap_or_default();
        let name = text("name");
        // needs another operating system, or changed on purpose (see docs/rust-migration.md)
        let different = [
            "monitors on linux",
            "launch with defaults", // `defaults_of_launch_are_applied`
            "launch with an unknown field",
            "launch missing program",
            "window opacity 0", // `opacity_0_is_a_value`
            "window opacity 0 and state",
        ];
        if different.contains(&name) {
            continue;
        }
        let (status, body, calls) = send(text("method"), text("path"), case["type"].as_str(), text("body")).await;
        let mut expected = case["answer"]["body"].clone();
        let mut body = body;
        if name.starts_with("ping") || name.starts_with("path with a slash") {
            expected["version"] = env!("CARGO_PKG_VERSION").into();
        }
        // the wording is different, but it's a list and names the same fields
        if let Some(old) = expected["message"].as_array() {
            let new = body["message"].to_string();
            for message in old {
                let field = message.as_str().unwrap().split([':', '.']).next().unwrap();
                if !new.contains(field) {
                    differences.push(format!("{name}: was about {field}, now {new}"));
                }
            }
            assert!(body["message"].is_array(), "{name}");
            expected["message"].take();
            body["message"].take();
        }
        if name == "broken json" {
            expected["message"].take();
            assert!(body["message"].take().is_string());
        }
        let was = (case["answer"]["status"].as_u64().unwrap() as u16, normalize(&expected, false));
        if was != (status, normalize(&body, false)) {
            differences.push(format!("{name}: was {} {expected}, now {status} {body}", was.0));
        }
        if normalize(&without_taps(&case["calls"]), false) != normalize(&calls, false) {
            differences.push(format!("{name}: called {}, now {calls}", case["calls"]));
        }
    }
    assert!(differences.is_empty(), "{} differences:\n{}", differences.len(), differences.join("\n"));
}

#[tokio::test]
async fn defaults_of_launch_are_applied() {
    let json = Some("application/json");
    let defaults = json!({"path": "notepad", "arguments": [], "waitTillFinish": false, "waitTimeout": 300.0});
    let (status, body, calls) = send("POST", "/process", json, r#"{"path": "notepad", "foo": 1}"#).await;
    assert_eq!((status, body, calls), (201, json!({"pid": 77}), json!([["launchExe", defaults]])));
    let (status, body, _) = send("POST", "/process", json, r#"{"path": "missing"}"#).await;
    let message = "Unable to execute createProcess because Failed to start process: spawn missing ENOENT";
    assert_eq!((status, body["message"].as_str()), (400, Some(message)));
}

#[tokio::test]
async fn mistakes_are_listed_with_the_names_from_json() {
    let mistakes =
        async |path: &str, body: &str| send("POST", path, Some("application/json"), body).await.1["message"].clone();
    assert_eq!(
        mistakes("/mouse/move-human", r#"{"x": 1, "y": 1.0, "curveIntensity": 5, "pixelsPerIteration": 1}"#).await,
        json!(["curveIntensity: greater than 1", "pixelsPerIteration: lower than 5"])
    );
    assert_eq!(mistakes("/keyboard/key-press", r#"[["f5"], 60, []]"#).await, json!([": Expected an object"]));
}

#[tokio::test]
async fn opacity_0_is_a_value() {
    let (status, _, calls) = send("PATCH", "/window/by-wid/5", Some("application/json"), r#"{"opacity": 0}"#).await;
    assert_eq!((status, calls), (204, json!([["setWindowOpacity", 5, 0.0]])));
}

#[tokio::test(start_paused = true)]
async fn held_keys_are_released_after_an_error() {
    let body = r#"{"keys": ["a", "fn", "b"], "holdKeys": ["alt"]}"#;
    let (status, body, calls) = send("POST", "/keyboard/key-press", Some("application/json"), body).await;
    let message = "Unable to execute keyPress because Key fn has no code";
    assert_eq!((status, body["message"].as_str()), (400, Some(message)));
    let expected = json!([
        ["keyToggle", "alt", [], true],
        ["keyToggle", "a", [], true],
        ["keyToggle", "a", [], false],
        ["keyToggle", "alt", [], false],
    ]);
    assert_eq!(calls, expected);
}

/// Sends the requests at the same time to one server, returns the calls.
async fn send_together(requests: &[(&str, &str)]) -> Value {
    let fake = Fake::default();
    let native = fake.clone();
    let native = NativeThread::start(|| Ok(Box::new(native))).unwrap();
    let router = paired::router(native, Arc::new(fake.clone()), &Switches::default());
    let mut running = Vec::new();
    for (path, body) in requests {
        let request = Request::post(*path).header("content-type", "application/json");
        let request = request.body(Body::from((*body).to_owned())).unwrap();
        running.push(tokio::spawn(router.clone().oneshot(request)));
        // the next one arrives while this one is still running
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    for response in running {
        assert_eq!(response.await.unwrap().unwrap().status(), 204);
    }
    fake.0.lock().unwrap().clone().into()
}

#[tokio::test]
async fn other_keys_wait_until_held_keys_are_released() {
    let calls = send_together(&[
        ("/keyboard/key-press", r#"{"keys": ["a"], "holdKeys": ["alt"]}"#),
        ("/keyboard/key-press", r#"{"keys": ["b"]}"#),
        ("/keyboard/key-press", r#"{"keys": ["c"], "holdKeys": ["control"]}"#),
        ("/keyboard/type-text", r#"{"text": "d"}"#),
        ("/keyboard/type-text", r#"{"text": "e", "keyDelay": 5}"#),
    ])
    .await;
    let expected = json!([
        ["keyToggle", "alt", [], true],
        ["keyToggle", "a", [], true],
        ["keyToggle", "a", [], false],
        ["keyToggle", "alt", [], false],
        ["keyToggle", "b", [], true],
        ["keyToggle", "b", [], false],
        ["keyToggle", "control", [], true],
        ["keyToggle", "c", [], true],
        ["keyToggle", "c", [], false],
        ["keyToggle", "control", [], false],
        ["typeString", "d"],
        ["typeString", "e"],
    ]);
    assert_eq!(calls, expected);
}

#[tokio::test]
async fn held_keys_wait_until_other_keys_are_released() {
    let calls = send_together(&[
        ("/keyboard/key-press", r#"{"keys": ["a"], "duration": 200}"#),
        ("/keyboard/key-press", r#"{"keys": ["b"], "holdKeys": ["alt"]}"#),
    ])
    .await;
    let expected = json!([
        ["keyToggle", "a", [], true],
        ["keyToggle", "a", [], false],
        ["keyToggle", "alt", [], true],
        ["keyToggle", "b", [], true],
        ["keyToggle", "b", [], false],
        ["keyToggle", "alt", [], false],
    ]);
    assert_eq!(calls, expected);
}

#[tokio::test]
async fn keys_without_held_keys_dont_wait() {
    let calls = send_together(&[
        ("/keyboard/key-press", r#"{"keys": ["a"], "duration": 200}"#),
        ("/keyboard/key-press", r#"{"keys": ["b"]}"#),
    ])
    .await;
    let expected = json!([
        ["keyToggle", "a", [], true],
        ["keyToggle", "b", [], true],
        ["keyToggle", "b", [], false],
        ["keyToggle", "a", [], false],
    ]);
    assert_eq!(calls, expected);
}

#[tokio::test(start_paused = true)]
async fn keys_are_pressed_as_fast_as_by_a_person() {
    for (body, expected) in [
        (r#"{"keys": ["c"]}"#, 90),
        (r#"{"keys": ["c"], "holdKeys": ["control"]}"#, 140),
        (r#"{"keys": ["c"], "holdKeys": ["control", "alt"]}"#, 160),
        (r#"{"keys": ["c"], "holdKeys": ["control"], "duration": 100}"#, 190),
    ] {
        let start = tokio::time::Instant::now();
        assert_eq!(send("POST", "/keyboard/key-press", Some("application/json"), body).await.0, 204);
        let took = start.elapsed().as_millis();
        // every pause can be a millisecond longer
        assert!((expected..expected + 10).contains(&took), "{body} took {took} ms");
    }
}

#[tokio::test(start_paused = true)]
async fn emoji_are_typed_as_one_character() {
    let body = r#"{"text": "a😀", "keyDelay": 5}"#;
    let (_, _, calls) = send("POST", "/keyboard/type-text", Some("application/json"), body).await;
    assert_eq!(calls, json!([["typeString", "a"], ["typeString", "😀"]]));
}

#[tokio::test]
async fn the_wheel_turns() {
    let json = Some("application/json");
    let scroll = async |body: &str| send("POST", "/mouse/scroll", json, body).await;
    assert_eq!(scroll(r#"{"direction": "DOWN"}"#).await, (204, json!(""), json!([["scroll", "Down", 1]])));
    assert_eq!(scroll(r#"{"direction": "LEFT", "steps": 5}"#).await.2, json!([["scroll", "Left", 5]]));
    for wrong in [r#"{}"#, r#"{"direction": "down"}"#, r#"{"direction": "UP", "steps": 0}"#] {
        assert_eq!(scroll(wrong).await.0, 400, "{wrong}");
    }
}

#[tokio::test]
async fn the_clipboard_is_read_and_changed() {
    let json = Some("application/json");
    assert_eq!(send("GET", "/clipboard", None, "").await, (200, json!({"text": "Тест\n"}), json!([])));
    // longer than commands usually are
    let text = "ї".repeat(500_000);
    let (status, _, calls) = send("PUT", "/clipboard", json, &json!({"text": text}).to_string()).await;
    assert_eq!(status, 204);
    assert!(calls == json!([["setClipboard", text]]));
    assert_eq!(send("PUT", "/clipboard", json, "{}").await.0, 400);
}

#[tokio::test]
async fn programs_return_their_output() {
    let body = r#"{"path": "ipconfig", "returnOutput": true}"#;
    let (status, body, calls) = send("POST", "/process", Some("application/json"), body).await;
    assert_eq!((status, body), (201, json!({"pid": 77, "exitCode": 3, "output": "hi\n"})));
    assert_eq!(calls[0][1]["returnOutput"], json!(true));
}

/// Size, the first and the last pixel.
fn read_png(data: &[u8]) -> (u32, u32, Vec<u8>, Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(data)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(pixels.len(), (info.width * info.height * 3) as usize);
    (info.width, info.height, pixels[..3].to_vec(), pixels[pixels.len() - 3..].to_vec())
}

#[tokio::test]
async fn screenshots_are_images() {
    let take = async |query: &str| {
        let (status, body, calls) = send_raw("GET", &format!("/screenshot{query}"), None, "").await;
        assert_eq!(status, 200, "{query}: {}", String::from_utf8_lossy(&body));
        (read_png(&body), calls)
    };
    let (image, calls) = take("").await;
    assert_eq!((image.0, image.1, image.2), (800, 600, vec![0, 0, 9]));
    assert_eq!(calls, json!([["getMonitorInfo", 65539], ["captureScreen", 0, 0, 800, 600]]));
    let (_, calls) = take("?mid=65537&x=790&y=10&height=5").await;
    assert_eq!(calls, json!([["getMonitorInfo", 65537], ["captureScreen", 790, 10, 10, 5]]));
    let (image, calls) = take("?wid=123&x=5&y=6&width=2&height=3").await;
    assert_eq!((image, calls), ((2, 3, vec![5, 6, 9], vec![6, 8, 9]), json!([["captureWindow", 123]])));
}

#[tokio::test]
async fn wrong_screenshots_are_errors() {
    for (query, expected) in [
        ("?mid=1&wid=2", "not both"),
        ("?mid=999", "Monitor not found"),
        ("?wid=999", "Window with current id not found"),
        ("?x=800", "the area isn't inside of the image, which is 800x600"),
        ("?x=2147483647&width=2147483647", "isn't inside"),
        ("?x=-1", "x: lower than 0"),
        ("?width=0", "width: lower than 1"),
        ("?mid=abc", "invalid digit"),
    ] {
        let (status, body, _) = send("GET", &format!("/screenshot{query}"), None, "").await;
        assert!(status == 400 && body["message"].to_string().contains(expected), "{query}: {body}");
    }
}

/// If this fails for a new endpoint, it has no switch in `protected_routes`.
#[tokio::test]
async fn every_endpoint_can_be_turned_off() {
    let off: Value = ["keyboard", "mouse", "windows", "processes", "files", "clipboard", "screenshots"]
        .map(|name| (name.to_owned(), Value::Bool(false)))
        .into_iter()
        .collect();
    let off: Switches = serde_json::from_value(off).unwrap();
    assert!(!serde_json::to_string(&off).unwrap().contains("true"));
    let api = api::openapi();
    let mut checked = 0;
    for (path, methods) in api["paths"].as_object().unwrap() {
        if path.starts_with("/connect") || path == "/app/ping" {
            continue;
        }
        let path = path.split('/').map(|part| if part.starts_with('{') { "1" } else { part }).collect::<Vec<_>>();
        for method in methods.as_object().unwrap().keys() {
            let (status, body, calls) = send_to(&off, &method.to_uppercase(), &path.join("/"), None, "").await;
            let body = String::from_utf8(body).unwrap();
            assert!(
                status == 403 && body.contains("is turned off in config.json"),
                "{method} {path:?}: {status} {body}"
            );
            assert_eq!(calls, json!([]));
            checked += 1;
        }
    }
    assert!(checked > 20, "{checked}");
    assert_eq!(send_to(&off, "GET", "/app/ping", None, "").await.0, 200);
}

#[tokio::test]
async fn only_one_part_is_turned_off() {
    let off = Switches { processes: false, ..Switches::default() };
    let (status, body, _) = send_to(&off, "GET", "/process?name=L2", None, "").await;
    let expected = json!({"message": "\"processes\" is turned off in config.json of this PC", "error": "Forbidden", "statusCode": 403});
    assert_eq!((status, serde_json::from_slice(&body).ok()), (403, Some(expected)));
    for path in ["/monitor", "/window/active", "/clipboard", "/screenshot"] {
        assert_eq!(send_to(&off, "GET", path, None, "").await.0, 200, "{path}");
    }
}
