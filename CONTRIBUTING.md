# Contributing

## Prerequisites
- [Rust](https://rustup.rs/), stable
- A C compiler: Visual Studio Build Tools with "Desktop development with C++" on Windows, `gcc` on Linux, `xcode-select --install` on macOS
- X11 on Linux

## Commands
```bash
cargo run                                    # run the server
cargo test --workspace                       # on Linux needs X and a window manager, see .github/workflows/pr.yaml.
                                             # on macOS the terminal needs the Accessibility permission
cargo clippy --workspace --all-targets       # must have no warnings
cargo fmt
cargo build --release                        # target/release/http-remote-pc-control
packages/macos/dmg.sh target/release/http-remote-pc-control # the app with the icon, only on macOS
cargo run -p api --example docs              # openapi/openapi.json and docs/API.md from the Rust source
```

## Crates
| Crate | Job |
|---|---|
| `app` | command line, `config.json`, logs, startup, the Accept question, HTTPS and iroh servers. The binary is `http-remote-pc-control` |
| `api` | all endpoints: request types with their limits, controllers and services |
| `native` | calls to the OS: `win32`, `linux` and `macos` with the same functions. `unix` is for both of the last ones |
| `identity` | keys, the ID, allowed keys, the one-time password and TLS. hotkey-hub has a copy, both must calculate the same |

On macOS the main thread only waits for events of the system, and everything else runs on another one: macOS stops apps that use keyboard layouts or screens elsewhere.

See [docs/rust-migration.md](docs/rust-migration.md) for the reasons behind the architecture.

## Connections

There is no CA: both apps save the public key of the other one. [The decision](https://github.com/akoidan/hotkey-hub/blob/main/docs/adr/0001-connect-pcs-with-iroh.md) explains why, and how iroh is used.

```mermaid
sequenceDiagram
    actor User
    participant Hub as hotkey-hub
    participant Relay as iroh lookup and relay
    participant PC as http-remote-pc-control

    PC->>Relay: Online with the ID key and the permanent key
    Note over Hub,PC: Pairing, once
    alt By address
        Hub->>PC: HTTPS
    else By ID
        Hub->>Hub: Calculate the ID key from the ID
        Hub->>Relay: Find the ID key
        Relay->>PC: Connect through the relay
    end
    Hub->>PC: POST /connect, with its permanent key
    opt oneTimePassword is on
        PC-->>User: Show 6 digits
        User->>Hub: Type them
        Hub->>PC: POST /connect/password
    end
    Hub->>PC: POST /connect/accept
    opt autoAccept is off
        PC->>User: main-pc [9FTA-M4XC-7KQD], Accept?
        User-->>PC: Accept
    end
    PC->>PC: Save allowed/main-pc.pub
    PC-->>Hub: ID and permanent public key
    opt oneTimePassword is off
        Hub->>User: Does it show P2XW-7HJD-5VNE?
        User-->>Hub: Yes
    end
    Hub->>Hub: Save pcs/K7QM-2XRD.pub

    Note over Hub,PC: Every command
    alt By address
        Hub->>PC: HTTPS, a new connection every time
    else By ID
        Hub->>Relay: Find the permanent key from pcs/K7QM-2XRD.pub
        Relay->>PC: Connect through the relay, it stays open
        Hub-->>PC: Switch to a direct connection if NAT allows it
    end
    Note over Hub,PC: Both prove their permanent keys
    Hub->>Hub: Stop if the key of the PC isn't in pcs
    Hub->>PC: POST /keyboard/key-press
    alt Key of hotkey-hub is in allowed
        PC-->>Hub: 204
    else
        PC-->>Hub: 401
    end
```

The relay is one of iroh's public servers. It only forwards encrypted data, so it can't read or change commands. Without internet, or with `"iroh": false`, only addresses work.

Every endpoint except `/connect` needs a paired key. New ones go to `protected_routes` in `crates/api/src/lib.rs`, with one of the switches from `switches.rs`. Tests check all of them.

## Changing the API
1. Request types are structs in `crates/api/src`. Validation, `openapi.json` and `docs/API.md` all come from them.
2. Run `cargo run -p api --example docs` and commit `docs/API.md`.
3. If the change is on purpose, update `crates/api/tests/openapi.json` too. A test compares the API with it.

# TODO
- **Power:** lock, sleep, restart and shut down this PC. Waking it up (Wake-on-LAN) only works from the same network, so another PC there that is on has to send the packet.
- **Rights per client:** `api` in `config.json` is the same for everybody. Let some clients only watch, or only read files and the clipboard. Keyboard, mouse, uploads and programs can't be limited one by one, each of them is enough to get full access.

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
