# Continue on Arch Linux

Context for Claude. Read this, then [rust-migration.md](rust-migration.md): decisions, architecture, known bugs and steps.

## State
http-remote-pc-control is rewritten from NestJS + C++ to Rust in `crates`, on the branch `rust`. The old code is still in the repo.

- **Windows:** all endpoints have real tests. The answers were compared with the old app, `openapi.json` is the same except the version.
- **Linux:** all tests of the workspace pass on Alpine in WSL with a virtual screen (Xvfb + Openbox): certificates, server, API, windows, focus, keys, layouts, mouse, processes. The app exits with 1 when the X server goes away.
- **Arch Linux:** all tests of the workspace pass with Xvfb + Openbox on 2026-12-31. hotkey-hub 4.0.0 loads every Lua config of hotkey-example-configs against this app.

Not checked: KDE, other real desktops, packages, the systemd service, GitHub workflows, hotkey-hub with a real Linux PC.

## To do on Linux
1. `sudo pacman -S rustup gcc xorg-server-xvfb openbox xorg-setxkbmap && rustup default stable`
2. All tests without touching your desktop:
   `xvfb-run sh -c "openbox & sleep 2; setxkbmap us,de; cargo test --workspace"`
3. In a real X11 session: `cargo test -p native`. It opens windows, takes the focus and presses keys in them. Don't type meanwhile.
4. By hand on KDE:
   - `POST /keyboard/set-layout` with an installed layout and with a missing one. It goes over D-Bus and was never run.
   - Focus a minimized window and one on another virtual desktop.
   - Move and maximize a window.
5. `systemctl --user` with the service: starts after login, restarts when the X server goes away.
6. As root: upload a file with `X-File-User`, see `docs/API.md`. Giving files to another user was never run.
7. hotkey-hub from another PC. Version 4.x.x needs the updated hotkey-hub.
8. Packages: install the 4.0.0 package from AUR and the `.deb`, and check the service starts.

Linux code: `crates/native/src/linux`. Everything else is shared, apart from a few `cfg`.

## Left to do on any OS
- `release.yaml` is rewritten for Rust and passes `actionlint`, but never ran.
- Release 4.0.0. The Node.js version is in the `http-remote-pc-control-nodejs` repo.

## Files that git doesn't bring
Certificates (`certs`, `gencert`). They're private keys: never print or commit them.

## How the user wants it
- Short, plain answers. No unexplained words or extra helpers.
- Structs are the only source: validation, `openapi.json` and `docs/API.md` come from them. After a change: `cargo run -p api --example docs`.
- Layers keep the same objects and methods as in the TypeScript version.
- Commit only when asked.
