# Rewrite http-remote-pc-control in Rust

> **Status, 2026-12-31:** steps 1-5 are done, nothing is committed. All tests pass on Windows and on Linux with a virtual screen. Next is step 6. For Linux see [continue-on-linux.md](continue-on-linux.md).

One cargo workspace in `crates/`, built next to `src/`. TypeScript and C++ are deleted only in the last step. The HTTP API stays the same, so PCs can be switched one by one. Going back means starting the old exe again.

It starts from branch `fix-sleep-block`, see [Fixes from this branch](#fixes-from-this-branch).

## Decided
- **Version 4.0.0.** The API itself doesn't change. The Rust hotkey-hub accepts 3 and 4, it has to be updated before the first PC is switched. The old Node hotkey-hub won't work with switched PCs.
- **macOS** is dropped for now and can be added later as another folder in `native`. The app doesn't start there today either.
- **Logs** print everything as now, typed text included.
- **Bugs** marked "fix" in [Bugs found](#bugs-found-in-the-current-code) get fixed during the rewrite, the rest stays as is.
- **REST framework:** `axum`, the most popular one, with `aide` for OpenAPI.
- **One source of truth:** the Rust struct of a request or answer, as the zod schema is today. Types, limits, defaults and descriptions are written there once. Validation, `openapi.json` and `docs/API.md` all come from it.
- **`openapi.json`** is generated from the Rust code and must be the same as today's, see [OpenAPI](#openapi).
- **OS code is ported from our `.cc` files**, not replaced by libraries like `enigo` or `sysinfo`. Only `windows`, `x11rb` and `zbus` are used, to make the calls.
- **New in Rust:** `POST /file` saves uploaded files, with folders. It uses multipart and has no size limit. Permissions and the owner are optional headers of each file. `scripts/upload.sh` sends a whole folder.
- No other extra features. For example, `GET /monitor` still answers 400 on Linux.

## What must stay the same
| Method | Path | Answer |
|---|---|---|
| GET | `/app/ping` | 200 `{status, version}` |
| POST | `/keyboard/key-press`, `/keyboard/type-text`, `/keyboard/set-layout` | 204 |
| GET | `/mouse/position` | 200 `{x, y}` |
| POST | `/mouse/move`, `/mouse/move-left-click`, `/mouse/move-human`, `/mouse/click` | 204 |
| GET | `/monitor` (Windows only), `/monitor/:mid/info` | 200 |
| GET | `/process?name=`, `/process/:pid` | 200 |
| POST | `/process` | **201** `{pid}` |
| DELETE | `/process?name=`, `/process/:pid` | 204 |
| GET | `/window/active`, `/window/by-wid/:wid` | 200 |
| PATCH | `/window/by-wid/:wid` | 204 |
| POST | `/window/by-wid/:wid/focus` | 204 |

- **Errors:** same status and shape: `{"message": ..., "error": "Bad Request", "statusCode": 400}`. For invalid input `message` is a list. Status and shape stay, the wording of validation messages will differ from zod's.
- **Failed OS calls are 400**, also "window not found": `Unable to execute getWindowInfo because Window with current id not found`.
- **Command line**, compared with `--help` of the current exe:
  - `--generate`: creates the CA, server and client certificates, then exits. Fails if there are some already.
  - `--generate --if-missing`: does nothing if all of them exist. The systemd service runs this before every start.
  - `--create-client-tls <name>`: creates one more client certificate in `certs/<name>`, signed by the existing CA, then exits.
  - `--port` (5000), `--cert-dir`, `--log-level` (`log`), `--help`, `--version`
- **Certificates:** same folders and file names. Certificates are still required. The existing ones keep working, so nobody has to generate them again, see [Certificates](#certificates).
- **Windows:** still refuses to start without Administrator, and waits for a key after a fatal error.
- **Timing:** the 100 ms pauses after each key (shortened later, see `keyboard/service.rs`), the 50 ms after a layout change, and the mouse curve.

## Crates
12 Nest modules become 4 crates. Most modules are one controller and one service, too small for a crate each.

- `native`: OS calls, replaces the C++. `win32/` and `linux/` with one file each for `keyboard`, `mouse`, `window`, `monitor`, `process`.
- `mtls`: `CertService` and `TlsService`.
- `api`: the HTTP API, one folder per old module: `keyboard`, `mouse`, `monitor`, `process`, `window`, `app`. Each has `controller.rs`, `service.rs`, `dto.rs`.
- `app`: command line, logger, TLS server, startup. Builds everything with plain constructors.

No longer needed: `asyncstore` (a `task_local!`), `global` and `native-module` (constructors), `random` (one function in `keyboard`), `utils` (one function, see below).

From hotkey-hub I'll copy the logger with its colors, the key tables and the workflows. A crate shared between two repos isn't worth it for that.

## Architecture
### Layer contracts
Same objects, method names and parameters as in TypeScript, in snake_case.

- **Controller:** path, input, status code, one line calling the service.
- **Service:** the logic: pauses between keys, mouse curve, which native calls to make.
- **Native:** the methods of `INativeModule`, still split in `WindowNative`, `MonitorNative`, `ProcessNative`, `KeyboardNative`, `MouseNative`. They are traits, so tests can use a fake one like the jest mocks today.

```rust
// controller.rs
pub fn routes() -> ApiRouter<KeyboardService> {
    ApiRouter::new().api_route("/keyboard/key-press", post_with(key_press, |o| {
        o.id("KeyboardController_keyPress").tag("Keyboard").summary("Press one or more keys")
    }))
}

async fn key_press(State(keyboard): State<KeyboardService>, Valid(body): Valid<KeyPressRequest>) -> Result<StatusCode, ApiError> {
    keyboard.key_press(body).await?;
    Ok(StatusCode::NO_CONTENT)
}

// dto.rs, the source of truth
#[derive(Deserialize, Validate, JsonSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[schemars(rename = "KeyPressRequestDto")]
pub struct KeyPressRequest {
    #[garde(length(min = 1))]          // checked, and "minItems": 1 in openapi.json
    pub keys: Vec<Key>,
    /// Duration of key beeing presssed
    #[garde(range(min = 50.0))]        // checked, and "minimum": 50 in openapi.json
    #[schemars(extend("default" = 50))]
    pub duration: Option<f64>,
    #[garde(skip)]
    pub hold_keys: Option<Vec<Key>>,
}
```

- Handlers are plain functions in `controller.rs`, one file per old controller. `axum` passes the service in through `State`.
- `Valid<T>` replaces `ZodValidationPipe`: parses the body, checks the limits, answers 400 and lists every limit that's broken.
- `@Safe400` becomes one function, `run("keyPress", args, work)`: logs the call and its result, and turns an error into the 400 text above. "Unsupported on this platform" comes from the native method itself.
- Errors are plain `Result`s, no bool + out parameter.

### OpenAPI
`openapi.json` comes from the code: `aide` takes the paths from the controllers, and `schemars` takes types, `garde` limits, `serde` defaults and `///` comments from the structs. A small command in `api` writes the file, replacing `yarn openapi`. `openapi/index.html`, GitHub Pages, the release file and the packages stay as they are.

**It must be the same as the file generated today.** Only `info.version` may differ. That includes:
- paths, status codes, `operationId` (`KeyboardController_keyPress`), tags and summaries
- schema names (`KeyPressRequestDto`), required fields, limits, defaults, allowed values, and every description word for word, typos too
- OpenAPI 3.1, `mutualTLS`, the `{host}` and `{port}` server, the `x-request-id` header on every endpoint

**How it's checked:** today's file is copied to `crates/api/tests/openapi.json` and committed, because `openapi/openapi.json` is in `.gitignore`. A test generates the new one and compares them; only the order of keys doesn't matter. If somebody changes an endpoint later, the test fails until the copy is updated too, so no change goes unnoticed.

**Tried with two endpoints** (`/keyboard/key-press`, `/mouse/move-human`, the one with the most limits): no differences to today's file, and each limit is written once. One function of about 25 lines finishes the file, as `swagger30to31` does today:
- removes number formats like `double` and the "or null" of optional fields
- adds `x-request-id` to every endpoint, and fixes the descriptions of bodies and answers

One exception: `duration` is documented with a default of 50, but the app doesn't apply it, the key is only tapped. The docs must stay the same, so this default was written for the docs only. Since then the app applies it too.

### API.md
New, this project has no Markdown docs today. The command that writes `openapi.json` also turns it into `docs/API.md`: every endpoint with its fields, types, limits, defaults and descriptions. It's never edited by hand. CI generates it again and fails if the committed file is different. Not tried yet.

### Request
1. TLS checks the client certificate.
2. A middleware takes `x-request-id`, or makes a random id of 4 characters, and puts it in a `tokio::task_local!`. Every log line of the request shows it.
3. Controller, service, native.
4. The answer is logged with the same id.

### Threads
- **Main thread:** HTTP, TLS and pauses, on single-threaded tokio, like Node today.
- **Native thread, one:** keyboard, mouse and window calls run here one after another, in the order they arrive.
  - Windows ties hotkeys, shared input and the keyboard layout to a thread, so the focus tricks need a fixed one. On Linux it owns the X connection.
  - Today these calls run on Node's main thread, so a window that hangs while we focus it freezes the whole server. In Rust `ping` and other requests still get answers.
- **Log thread:** a paused console (selected text, Pause key) must not block requests. Same as now: at most 5000 waiting lines, then the oldest are dropped and counted.
- **Process search and kill:** short background tasks (`spawn_blocking`), so they don't delay key presses.

## Library replacements
| Now | Rust |
|---|---|
| NestJS, express | `axum` 0.8 |
| Node `https` | `axum-server` 0.9 with `rustls`, client certificate required |
| zod schema | a Rust struct, the one source of truth |
| zod validation | `serde` checks the struct's types and unknown fields, `garde` its limits |
| `@nestjs/swagger`, `@anatine/zod-*` | `aide` 0.15 with `schemars` 0.9, read the same struct |
| node-forge | `rcgen` 0.14 |
| yargs | `clap` 4 |
| cli-color, ConsoleLogger | `tracing` with hotkey-hub's formatter |
| AsyncLocalStorage | `tokio::task_local!` |
| N-API C++, Windows | `windows` 0.101 |
| N-API C++, Linux: libX11, libXtst, xcb-ewmh, xkbfile | `x11rb` 0.14 |
| libdbus (KDE layouts) | `zbus` 6, called through `zbus::block_on` |
| `taskkill`, PowerShell, `pkill`, `pgrep`, `kill` | direct OS calls |
| jest, supertest | `cargo test`, `tower`'s `oneshot` |
| cmake-js, esbuild, SEA, postject, patch-package, eslint | cargo, clippy |

- **REST framework:** `axum` has by far the most downloads (223 million in 90 days, `actix-web` has 15). mTLS with certificates from the current exe was tested on `axum-server`.
- **OpenAPI:** `utoipa` is more popular than `aide` (31 against 3 million), but it doesn't read `garde`'s limits, so each one would be written twice. `aide` uses `schemars` 0.9, while 1.x is out; that only matters if we need something new from it.
- **Not used for OS calls:** `enigo` sends F-keys as key codes instead of scan codes, types text without real key presses, and places the mouse by the main monitor only. `sysinfo` and `display-info` lack some of the values we return. No library covers our ways to focus a window.
- **Linux packages:** `x11rb` and `zbus` are pure Rust, so `libxtst`, `xcb-util-wm` and `libdbus` are no longer dependencies.
- **Size:** the exe is 96 MB now. The Rust hotkey-hub is about 9 MB, this should be similar.

## Issues you will face
### From C++
The OS calls are the same functions with the same arguments, only the N-API layer around them disappears. I compared the `.cc` files with the Rust libraries:
- **Windows:** all 70 functions they call are in the `windows` crate, made by Microsoft. Only C macros are missing: `CreateWindowA` (use `CreateWindowExA`), `HIBYTE`, `LOBYTE`, `MAKELANGID`, `MAKELCID`.
- **Linux:** `x11rb` doesn't call libX11, it talks to the X server itself. The X11 requests we need are there, but Xlib helpers aren't: `XStringToKeysym` and `XKeysymToKeycode` become a table and a small function. D-Bus calls go through `zbus`. This part is more of a rewrite than a translation.
- **`unsafe`:** every Windows call needs it. The compiler can't check those lines, so they stay inside `native`.
- **What can go wrong** is behaviour, not calling: forgetting to close a handle, or making a call on the wrong thread. A small wrapper closes handles automatically, the native thread solves the other.

### From HTTP
- **A closed connection cancels the request** (seen in a small test server). Node finishes a request even if the client is gone. In Rust it's dropped in the middle, so pausing a shortcut in hotkey-hub could leave Alt pressed on that PC. Every request therefore runs in its own task that always finishes.
- **Big numbers.** `creationTime` as `f64` would be sent as `1.3e17`, and the Rust hotkey-hub can't read that as an integer. Ids, times and memory must be integers.
- **Fractions are allowed today**, e.g. `x: 10.5`, and C++ cuts them off. The structs have to accept them too.
- **IPv6:** Node listens on IPv4 and IPv6 at once. On Windows a Rust socket doesn't do that by default.
- **HTTP/1.1 only**, as now.

### Certificates
Tested on this PC with certificates made by the current exe and a small Rust server:
- the current client certificate is accepted
- a new one, made in Rust and signed by the current CA, is accepted as well
- a client without a certificate is refused

New keys will be ECDSA instead of RSA, because `ring` can't create RSA keys. On Linux, private keys get saved so that only the user can read them.

### From Windows
- **Key presses are sent as scan codes**, with a special flag for arrows, Home, right Ctrl and so on. Games may depend on it, so the code is moved over exactly.
- **Focus** has four ways in a fixed order: normal, empty mouse input, F24 hotkey, shared input. All four stay, in that order.
- **Order of process ids matters.** hotkey-hub's `Alt+2` assigns windows to characters by it. PowerShell returns them sorted by name, then id, so the Rust version must do the same.
- **Process names have no `.exe`** when searching (any part of the name matches), but need it when killing by name.
- **Screen scaling:** the current exe doesn't declare DPI support, so Windows gives it scaled coordinates. The Rust exe must not declare it either, or saved mouse coordinates would shift.
- **Antivirus** may complain about a new unsigned exe that sends keys. The README already covers it.

### From Linux
- `x11rb` has no key name tables. They're in hotkey-hub already.
- If the X server goes away, the app must exit with an error so systemd restarts it.
- I only test on Windows. You'll continue on Arch with a `continue-on-linux.md`, as with hotkey-hub.

## Fixes from this branch
Mostly from commit `a87ccb5`; QuickEdit, the process priority and the Linux service are older. None of them come for free in Rust, Windows treats a Rust exe the same way.

| Problem | Fix to move over |
|---|---|
| Paused console (selected text, Pause key) froze the server | Everything is printed from the log thread, at most 5000 waiting lines. In Rust also panics and messages from `native`. If output is redirected to a file, stdout and stderr stay separate. |
| A click in the console paused it | QuickEdit and insert mode are turned off at startup |
| Windows 11 slowed the app down in the background | Power throttling is turned off at startup. The process priority stays "above normal", as `setPriority(-2)` does now. |
| "SetForegroundWindow blocked by windows" | The four ways to focus, in the same order. Shared input is skipped if the active window hangs. The final error still names the active window's pid, the lock timeout and the Administrator hint. |
| The Windows task stopped after 3 days or on battery | Only the task settings in the README, they stay |
| The Linux service started before the desktop | The changes in `http-remote-pc-control.service` stay |

New in Rust: before the app exits, it waits up to a second for the log thread, so the last error is always visible.

Tests: port `console-logger.spec.ts`, and block the log output in a test while requests still get answers. By hand on Windows: press Pause in the console and send a request, then focus a window while another app is in front.

## Bugs found in the current code
From reading the code; those marked ✔ I also ran.

| Where | What happens | |
|---|---|---|
| `POST /process` ✔ | Without `arguments` it fails with "Cannot read properties of undefined". The documented default is never applied. | fix for `arguments` |
| same | `waitTimeout` is documented as 300 ms, but without it the app waits about 1 ms. | fix: 300 ms, as documented. hotkey-hub always sends a value, so nothing changes for it |
| Windows `set-layout` | Expects a code like `00000409`, but the API only allows names like `us`. For `us` it switches to the previous layout. | fix: table of names |
| Windows kill by name or pid | "Not found" is only recognized on English Windows, elsewhere it's 500 instead of 400. Names with spaces don't work. | fix |
| Windows `show` | Showing a hidden window works but answers 400. | fix |
| Windows opacity | A normal window reports `0` instead of `1`. Setting it for the first time can answer 400 although nothing failed. | fix |
| Opacity `0` | Ignored, and refused if it's the only property. | fix |
| Windows mouse | A negative coordinate moves to the right or bottom edge, not to 0. | fix |
| Windows mouse | `x` and `y` count from the leftmost monitor, window bounds from the primary one. | keep, configs rely on it |
| Windows `type-text` | Emoji fail. Ukrainian `і`, `ї`, `є` are typed with the Russian layout and fail. | fix |
| Keys without a code: `fn`, `cmd`, `menu` on Linux, `lights_*` on Windows | Answers 204 and does nothing. | fix: 400 |
| Linux `'` key | Doesn't work, and is skipped in `type-text`. Letters outside ASCII are skipped as well. | fix `'`, 400 for the rest |
| Linux process info | `parentPid` and CPU times are always 0. `isElevated` is about this app, not the process. | fix |
| Linux search by name | Nothing found is a 500. Windows returns `[]`. | fix |
| Linux layout without KDE | Ignores the requested layout and takes the next one. | fix |
| Linux window title | Can be cut off. | fix |
| Linux mouse buttons | `RIGHT` presses the middle button and `MIDDLE` the right one. | fix, found while porting |
| Linux unknown window id | Changing a window that doesn't exist answers 204. | fix: 400, as on Windows; found while porting |

## Steps
1. **Record the old app.** A script sends every endpoint valid and invalid requests and saves status and body. Only harmless ones run for real, the rest go to the fake native module from the jest tests.
2. Workspace, CI, logger, command line, `mtls`. Then `/app/ping` over real mTLS, called from hotkey-hub.
3. `api` with a fake `native`: all endpoints, validation, errors, `openapi.json`. Port the jest tests, compare the answers with step 1. The [OpenAPI](#openapi) test must pass. Then generate [API.md](#apimd).
4. `native` for Windows: keyboard and focus first, they're the riskiest. Then mouse, window, monitor, process. Port `native-service.spec.ts` with its test window.
5. `native` for Linux. Tested in WSL with Xvfb and Openbox, not on a real desktop.
6. You try it on one Windows PC with hotkey-hub: `login-all` and `tyrs-after-ban-rb`. Then the others, one by one.
7. You continue on Arch: tests under X11 and KDE, packages.
8. Update release, deb, AUR, README and CONTRIBUTING. Delete TypeScript, C++ and the yarn files.

**Build folder:** C: has only about 0.6 GB free and a build needs 2-3 GB, so on this PC it goes to D: (219 GB free) through `CARGO_TARGET_DIR`.

**Done when:** every jest test is ported, `openapi.json` is the same as today's except the version, the step 3 comparison only shows the fixes above, and you've used it on real PCs with Windows and X11.
