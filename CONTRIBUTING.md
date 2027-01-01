# Contributing

## Prerequisites
- [Rust](https://rustup.rs/), stable
- A C compiler: Visual Studio Build Tools with "Desktop development with C++" on Windows, `gcc` on Linux
- X11 on Linux. macOS isn't supported, the [Node.js version](https://github.com/akoidan/http-remote-pc-control-nodejs) is the last one that runs there.

## Commands
```bash
cargo run                                    # run the server
cargo test --workspace                       # on Linux needs X and a window manager, see .github/workflows/pr.yaml
cargo clippy --workspace --all-targets       # must have no warnings
cargo fmt
cargo build --release                        # target/release/http-remote-pc-control
cargo run -p api --example docs              # openapi/openapi.json and docs/API.md from the Rust source
```

## Crates
| Crate | Job |
|---|---|
| `app` | command line, `config.json`, logs, startup, the Accept question, HTTPS and iroh servers. The binary is `http-remote-pc-control` |
| `api` | all endpoints: request types with their limits, controllers and services |
| `native` | calls to the OS: `win32` and `linux` with the same functions |
| `identity` | keys, the ID, allowed keys, the one-time password and TLS. hotkey-hub has a copy, both must calculate the same |

See [docs/rust-migration.md](docs/rust-migration.md) for the reasons behind the architecture, and [the decision about keys and pairing](https://github.com/akoidan/hotkey-hub/blob/main/docs/adr/0001-connect-pcs-with-iroh.md).

Every endpoint except `/connect` needs a paired key. New ones go to `protected_routes` in `crates/api/src/lib.rs`, a test checks all of them.

## Changing the API
1. Request types are structs in `crates/api/src`. Validation, `openapi.json` and `docs/API.md` all come from them.
2. Run `cargo run -p api --example docs` and commit `docs/API.md`.
3. If the change is on purpose, update `crates/api/tests/openapi.json` too. A test compares the API with it.

# Bugs

### Foreground
```txt
setForegroundWindow blocked by windows, place focus on http-remote-pc-control terminal to override
```
Fixes to try that didnt work:

1) 
```
reg add "HKCU\Control Panel\Desktop" /v ForegroundLockTimeout /t REG_DWORD /d 0 /f
```
