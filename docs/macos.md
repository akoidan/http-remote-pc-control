# Add macOS support

> **Status, 2027-01-01:** released in 4.2.0 of both apps. Left: autostart with `launchd`, a certificate that keeps the permission after updates, and an [`.app` with the icon](#next-an-app-with-the-icon).

For both [hotkey-hub](https://github.com/akoidan/hotkey-hub) and http-remote-pc-control, on the branch `macos-support` of each. Intel and Apple Silicon.

## Decided
- **Default port is 5525** on every OS, instead of 5000, which macOS uses itself. There's no fallback to 5000: old versions and saved configs have to be changed by hand.
- **The old C++ code for macOS isn't ported.** It was abandoned and maybe never worked. The new code is written from Apple's documentation, and every function is tested.
- **Same structure as Windows and Linux:** one more folder `macos` in the `native` crate of each app, with the same functions. Nothing else changes, except small `cfg`s.
- **Apple Silicon is tested on GitHub**, Intel on a real Mac.

## Libraries
**No automation library** like `enigo`, `rdev` or `global-hotkey`, for the same reasons as on [Windows and Linux](rust-migration.md#library-replacements). The question is only how to call macOS itself.

### hotkey-hub: nothing new
It needs about 10 C functions of Carbon, which is part of macOS. They are declared by hand in one file. `objc2-carbon` exists, but almost nobody uses it.

### http-remote-pc-control: only bindings
| Crate | For | |
|---|---|---|
| `libc` | processes, file owner | already used on Linux |
| `regex` | search by process name | already used on Linux |
| `objc2`, `objc2-core-foundation`, `objc2-foundation`, `dispatch2` | base of the ones below | already in the build, because of iroh |
| `objc2-core-graphics` | keys, mouse, monitors, list of windows | **new** |
| `objc2-application-services` | Accessibility: move, focus and minimize windows | **new** |
| `objc2-app-kit` | size without menu bar and Dock, media keys | **new** |

They contain no logic, only declarations made from Apple's headers. Apple has no own Rust libraries, `objc2` is the usual community project. They are only downloaded for macOS.

**Without them** it's possible too: about 50 functions declared by hand. I advise against it: a wrong declaration compiles, and can work on Intel but crash on Apple Silicon, which we can't try here.

Keyboard layouts are in Carbon, so those few functions are declared by hand here as well.

## What is already checked
On an Intel Mac with macOS 15.7, with small test programs:

| | Result |
|---|---|
| iroh | Works: found by public key through the real servers, then switched to a direct connection. Both ends were on the same Mac |
| Shared code | All tests of hotkey-hub except `app` and `native` pass. Here only `identity` could be tested, the rest needs `native` |
| Global hotkeys | `RegisterEventHotKey` works on its own thread, as on Windows, and needs no permission dialog |
| Key presses | Work, if the process is allowed to use Accessibility |
| Window titles | Accessibility has them. The list of windows only has them with the Screen Recording permission, so it isn't used for titles |
| Monitors, media keys, process info | Can be read or created on the native thread. Media keys weren't sent yet |

## hotkey-hub
| Part | How |
|---|---|
| Hotkeys | `RegisterEventHotKey`. One thread registers and waits, requests go through a channel as on Windows |
| Modifiers | `win`, `meta` and `cmd` are Command, `alt` is Option. Left and right are the same, as on Windows. `fn` is an error |
| Keys | By their place on a US keyboard, so a shortcut also works while another layout is active |
| Already used | macOS lets several apps have the same hotkey. Only a second one in this app, or one that another app took exclusively, is an error |
| Window title | Same escape sequence as on Linux |
| `platform` in Lua | `darwin`. Now it would say `linux` |
| Config folder | `~/.config/hotkey-hub`, as on Linux |

## http-remote-pc-control
| Part | How |
|---|---|
| Keys | `CGEvent`. Every event has to say which modifiers are held, so the app remembers them. F-keys and arrows also need the Fn flag, otherwise hotkeys don't react to them |
| Media keys, brightness | `NSEvent` of the type "system defined" |
| Text | `CGEvent` with the character itself, so every language and emoji works with any layout. If the active layout has a key for it, that key is used |
| Layout | `TISSelectInputSource`, only layouts that are turned on in System Settings |
| Mouse | `CGEvent`. A move with a pressed button has to be sent as a drag |
| Monitors | `CGDisplay`, and `NSScreen` for the size without menu bar and Dock. Both lists work, unlike on Linux |
| Windows | Accessibility for everything except the ids, which come from the list of windows |
| Processes | `libproc` and `sysctl`. Searching works as on Linux |
| Files | Same code as on Linux |
| Start | Without the Accessibility permission it shows the system dialog and explains what to do |

Coordinates are points, not pixels: a Retina display with 4096 pixels is 2048 wide. Mouse, windows and monitors all use the same ones.

### What macOS can't do
| | Answer |
|---|---|
| Opacity of other apps' windows | 400, unsupported. Reading it works |
| `hide` for one window | hides the whole app |
| `f21`-`f24`, `insert`, `print_screen`, `pause`, `scroll_lock`, `num_lock`, `caps_lock` | 400. Macs don't have them, except `caps_lock`, which was never tried |
| Windows on other desktops of Mission Control | 400 |

## Risks
- **Connecting a window id with its Accessibility object** needs `_AXUIElementGetWindow`, which Apple doesn't document. Many window managers use it, and it works on macOS 15.
- **Permissions after an update:** macOS recognizes an unsigned app by its content, so it may have to be allowed again after every update. Signing needs an Apple Developer account for $99 a year.
- **Started from a terminal**, the permission belongs to the terminal, not to the app. So it has to be tested with autostart as well.
- **Local network:** macOS 15 can ask whether an app may use it. Not tried yet.
- **Held modifiers:** if the app crashes while it holds Shift, it stays pressed for the whole Mac. They are released when a request fails.
- **Password fields** can block hotkeys or key presses. Not tried yet.

## Steps
1. **Port 5525** in both repos, with a note for upgrades.
2. **hotkey-hub:** `native/src/macos`, `platform`, the real key press test. To check: hotkeys with only Option, like `Alt+1` from the README.
3. **http-remote-pc-control, start and keyboard:** permission, files, processes, keys, text, layouts.
4. **Mouse and monitors.**
5. **Windows**, with a test like `tests/linux.rs`: it opens its own window, moves it, focuses it, presses keys in it.
6. **Both together:** hotkey-hub and http-remote-pc-control on this Mac, then with another PC, in both directions, by address and by ID.
7. **GitHub:** tests on an Apple Silicon runner, Intel is built there too. Tests that need the Accessibility permission are skipped if the runner doesn't have it, and say so.
8. **Release:** one file for both processors, autostart with `launchd`, README and CONTRIBUTING.

**Done when:** all tests pass on Intel here and on Apple Silicon on GitHub, clippy has no warnings, and a hotkey on the Mac controls another PC and the other way round.

## Next: an `.app` with the icon
For both apps. Nothing of this is built or tried yet.

- **Why:** on macOS an icon belongs to an `.app`, a single file can't have one. The icon is `assets/<name>.svg` in each repo, macOS needs an `.icns` made from it.
- **It still runs in a terminal**, without a window of its own. A double-clicked `.app` has no terminal, so it only opens Terminal and starts the program there. The Dock then shows the icon of Terminal.
- **The single file and the formula stay**, for people who use a terminal.
- **Homebrew:** a cask in `Casks/` of the same repo, installed with `brew install --cask`. It should also add the command, like the formula does. To check: whether both can have the same name.
- **Not signed:** macOS blocks downloaded apps that aren't signed. To try: what the user has to click, and whether the cask can avoid it.
- **Accessibility permission** of http-remote-pc-control: to check whether macOS asks for the `.app`, for Terminal or for the program, and whether it stays after an update.
- **Release:** build the `.app` in `release.yaml`, pack it, and update the version and checksum of the cask like those of the formula.

## Found while porting
- **Layouts and screens only work on the main thread**, otherwise macOS can stop the app. So it waits for events, and the app runs on another thread.
- **The mouse moves up to 17 ms after the call.** A click right after it would be at the old place, so moving waits for it.
- **The mouse can leave the screen**, so positions are limited as on Windows.
- **Asking for one window doesn't find minimized ones**, so the whole list is searched.
- **CPU times** have another unit on Apple Silicon. A test compares them with `getrusage`.

## Answered
- The `objc2` crates are fine.
- There is no Apple Developer account, so releases aren't signed. To try: a self-made certificate may keep the permission after updates.
