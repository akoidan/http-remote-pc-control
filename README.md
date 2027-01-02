<div align="center">

<img src="assets/http-remote-pc-control.svg" width="112" alt="HTTP Remote PC Control icon">

# HTTP Remote PC Control

[![License](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/akoidan/http-remote-pc-control/blob/main/LICENSE) [![Coverage](https://coveralls.io/repos/github/akoidan/http-remote-pc-control/badge.svg?branch=main)](https://coveralls.io/github/akoidan/http-remote-pc-control?branch=main) [![Build Status](https://github.com/akoidan/http-remote-pc-control/actions/workflows/release.yaml/badge.svg)](https://github.com/akoidan/http-remote-pc-control/actions/workflows/release.yaml)

</div>

Lets your other PCs control this one: keyboard, mouse, windows, programs, files, clipboard and screenshots. Use it with [hotkey-hub](https://github.com/akoidan/hotkey-hub) to do that with hotkeys, or call its [HTTP API](#api) from your own programs.

## Quick start

1. [Install](#install) and start it on the PC that should be controlled. The window title shows the ID of this PC: `http-remote K7QM-2XRD`.
2. On the other PC run `hotkey-hub --pair K7QM-2XRD`, or use the address of this PC instead of the ID.
3. This PC asks whether to accept the other one. Compare the code with the title of hotkey-hub and select Accept.

Only accepted PCs can control this one.

## Install

| System | How |
|---|---|
| Windows | Download [`http-remote-pc-control.exe`](https://github.com/akoidan/http-remote-pc-control/releases/latest/download/http-remote-pc-control.exe) and run it. It asks for administrator rights |
| Ubuntu | Download [`http-remote-pc-control.deb`](https://github.com/akoidan/http-remote-pc-control/releases/latest/download/http-remote-pc-control.deb), then `sudo apt install ./http-remote-pc-control.deb` |
| Arch Linux | `yay -S http-remote-pc-control` |
| Other Linux | Download [`http-remote-pc-control.elf`](https://github.com/akoidan/http-remote-pc-control/releases/latest/download/http-remote-pc-control.elf), then `chmod +x http-remote-pc-control.elf`. Needs X11 |
| macOS 11+, in a terminal | `brew tap akoidan/http-remote-pc-control https://github.com/akoidan/http-remote-pc-control && brew trust akoidan/http-remote-pc-control && brew install http-remote-pc-control`. At the first start [allow it](#permission-on-macos) to control the Mac |
| macOS 11+, with an icon | Download the app for [Apple Silicon](https://github.com/akoidan/http-remote-pc-control/releases/latest/download/http-remote-pc-control-macos-arm64.dmg) (M1 and newer) or [Intel](https://github.com/akoidan/http-remote-pc-control/releases/latest/download/http-remote-pc-control-macos-x86_64.dmg), and drag it to Applications. [First start](#app-on-macos) |

### Linux service
Start it as the user who is logged in to X:
```bash
systemctl --user enable --now http-remote-pc-control
journalctl --user -o cat -u http-remote-pc-control -f # logs
```
A service can't ask whether to accept a PC. To pair, turn on `oneTimePassword` and `autoAccept` in the [settings](#settings): the password is in the logs. Turn them off afterwards.

### App on macOS
It isn't signed by Apple, so macOS blocks it the first time: click **Open Anyway** in **System Settings** → **Privacy & Security**. You may have to do it again after an update.

The app runs in a Terminal window. It doesn't add the command `http-remote-pc-control`, so for arguments use the whole path:
```bash
"/Applications/HTTP Remote PC Control.app/Contents/MacOS/http-remote-pc-control" --help
```

### Permission on macOS
macOS asks for it at the first start: turn the app on in **System Settings** → **Privacy & Security** → **Accessibility** and start it again. Your terminal doesn't need it. If the terminal already has it, the app uses that and doesn't ask. After an update you may have to do it again: remove the app from the list and add it.

Screenshots need one more permission in the same place: **Screen Recording**. macOS asks for it at the first screenshot, start the app again after that. If your terminal already has the Accessibility permission, macOS asks for the terminal instead of the app. Newer versions of macOS also ask from time to time whether the app may "bypass the system private window picker": click **Allow**.

Some things are different on a Mac:
- `meta`, `win` and `cmd` are Command, `alt` is Option.
- `hide` hides the whole app, and the opacity of windows can't be changed.
- Windows on other desktops of Mission Control can't be controlled.
- Programs are started by the file inside, like `/Applications/Safari.app/Contents/MacOS/Safari`, or with `open` and the arguments `-a`, `Safari`.

### Autostart on Windows
Run this in PowerShell as administrator, with the path of your exe:
```ps1
$exe = "C:\Tools\http-remote-pc-control.exe"

Register-ScheduledTask -TaskName "RemotePcControl" -Force `
    -Action (New-ScheduledTaskAction -Execute $exe) `
    -Trigger (New-ScheduledTaskTrigger -AtLogOn) `
    -Principal (New-ScheduledTaskPrincipal -UserId $env:USERNAME -RunLevel Highest) `
    -Settings (New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -Priority 4)
```
Without these settings Windows stops it after 3 days or on battery, and gives it a low priority.

## Settings

`config.json` is created at the first start in `%APPDATA%\http-remote-pc-control` on Windows and `~/.config/http-remote-pc-control` on Linux and macOS. Restart after a change.

| Setting | Default | |
|---|---|---|
| `id` | random | other PCs find this one by it. Delete the line to get a new one |
| `title` | `"http-remote"` | window title before the ID: `Living room K7QM-2XRD` |
| `port` | `5525` | TCP for HTTPS, UDP for iroh |
| `logLevel` | `"log"` | `fatal`, `error`, `warn`, `log`, `debug` or `verbose` |
| `iroh` | `true` | this PC can be found by its ID, also from other networks. `false`: only by its address |
| `pairing` | `true` | new PCs can ask for access. Accepted ones always work |
| `oneTimePassword` | `false` | 6 digits from this PC have to be typed on the other one first |
| `autoAccept` | `false` | the right password is enough, nobody has to accept. Needs `oneTimePassword` |
| `api` | all `true` | what other PCs may use: `keyboard`, `mouse`, `windows`, `processes`, `files`, `clipboard`, `screenshots`. `false` turns one off for everybody |

To only let others watch, turn off `keyboard`, `mouse`, `processes` and `files` together. One of them is enough to turn the rest on again, e.g. by typing into a terminal.

Other files in this folder:

| File | |
|---|---|
| `allowed/` | public keys of accepted PCs. Delete a file to take the access away, no restart needed |
| `private.key` | key of this PC, keep it secret |
| `https.crt`, `https.key` | certificate for programs other than hotkey-hub, and its secret key |

## API

All requests are described on [GitHub Pages](https://akoidan.github.io/http-remote-pc-control/), and in [`openapi.json`](https://github.com/akoidan/http-remote-pc-control/releases/latest/download/openapi.json).

Your program needs its own key. Create it on the controlled PC:
```bash
http-remote-pc-control --create-client my-script
```
It makes `my-script.crt` and `my-script.key` in the current folder, and they work right away. Move them to the PC with your program and keep the `.key` secret. To take the access away, delete `my-script.pub` in `allowed`.

**Postman:** in **Settings** → **Certificates** → **Add Certificate** enter the address and the port of the controlled PC, and select the two files. In **Settings** → **General** turn off **SSL certificate verification**, because the PC has no certificate from an official authority.

**curl:** `curl --insecure --cert my-script.crt --key my-script.key https://192.168.1.20:5525/app/ping`. On Windows run it in WSL: the curl of Windows and of Git Bash can't read these files.

**Node.js:**
```js
const {readFileSync} = require('fs');
const {request} = require('https');

const req = request({
  host: '192.168.1.20',
  port: 5525,
  method: 'POST',
  path: '/keyboard/key-press',
  headers: {'content-type': 'application/json'},
  key: readFileSync('my-script.key'),
  cert: readFileSync('my-script.crt'),
  ca: readFileSync('https.crt'), // from the config folder of the controlled PC. Node.js only connects to PCs it knows
  checkServerIdentity: () => undefined, // the name in it is always localhost
}, res => {
  console.log(res.statusCode);
  res.pipe(process.stdout);
});
req.end(JSON.stringify({keys: ['a'], holdKeys: []}));
```

## Help

- **An antivirus deletes the exe:** in Windows Security open **Virus & threat protection** → **Protection history** and allow it, or add an exclusion.
- **The window closes at once:** start the exe from PowerShell to see the error.
- **All arguments:** `http-remote-pc-control --help`

## Development
See [CONTRIBUTING.md](CONTRIBUTING.md).
