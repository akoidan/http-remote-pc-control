[![License](https://img.shields.io/badge/license-MIT-blue.svg)](https://github.com/akoidan/http-remote-pc-control/blob/main/LICENSE) [![Coverage](https://coveralls.io/repos/github/akoidan/http-remote-pc-control/badge.svg?branch=main)](https://coveralls.io/github/akoidan/http-remote-pc-control?branch=main) [![Build Status](https://github.com/akoidan/http-remote-pc-control/actions/workflows/release.yaml/badge.svg)](https://github.com/akoidan/http-remote-pc-control/actions/workflows/release.yaml)

# HTTP Remote PC Control
Allows remote control a PC using HTTP API. Events include:
 - Mouse movement and clicks
 - Keyboard events
 - Running executable files or terminating processes
 - Window operations like focus and resize

You can also use [hotkey-hub](https://github.com/akoidan/hotkey-hub) for managing PC via system-wide keyboard shortcuts on a remote PC.

## API Documentation
- Check [GitHub Pages](https://akoidan.github.io/http-remote-pc-control/) for the latest API specification.
- For specific versions, use `openapi.json` from [releases](https://github.com/akoidan/http-remote-pc-control/releases). You can load this file into OpenAPI tools, e.g. [Swagger Editor](https://editor.swagger.io/)

## Get started

### Who can control this PC
Only PCs whose public keys are saved in `%APPDATA%/http-remote-pc-control/allowed`, where `APPDATA` is `$XDG_CONFIG_HOME` (or `~/.config` if it's not set) on linux and `C:\Users\<username>\AppData\Roaming` on Windows. The directory can be changed with `--config-dir`.

**hotkey-hub:** start http-remote-pc-control, its title shows the ID of this PC. Then run on the other PC:
```bash
hotkey-hub --pair K7QM-2XRD
```
A question appears here. Compare the code in it with the title of hotkey-hub and select Accept.

To copy the keys by hand instead, see [Without pairing](https://github.com/akoidan/hotkey-hub#without-pairing).

**Other programs, like Postman or curl:** make a key and a certificate, and put the public key into `allowed`:
```bash
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 36500 -subj /CN=my-script -keyout my-script.key -out my-script.crt
openssl pkey -in my-script.key -pubout -out my-script.pub # copy it to allowed/my-script.pub
```
The server's own certificate for them is `https.crt` in the same directory.

To take away the access delete the file in `allowed`, a restart isn't needed.

### Settings
`%APPDATA%/http-remote-pc-control/config.json` is created at the first start:

| Setting | Default | |
|---|---|---|
| `id` | random | Other PCs find this one by it. Delete the line to get a new one |
| `title` | `"http-remote-pc-control"` | Title of the window, after the ID: `[K7QM-2XRD] Living room` |
| `port` | `5000` | TCP for HTTPS and UDP for iroh |
| `logLevel` | `"log"` | `fatal`, `error`, `warn`, `log`, `debug` or `verbose`. `--log-level` wins over it |
| `iroh` | `true` | PCs from other networks can connect, see [NAT](#nat) |
| `pairing` | `true` | New PCs can ask for access. Paired ones always work |
| `oneTimePassword` | `false` | Shows 6 digits that have to be typed on the other PC, and only then asks |
| `autoAccept` | `false` | Doesn't ask if the one-time password is right. Needs `oneTimePassword` |

A Linux service has no terminal to ask in. To pair turn on `oneTimePassword` and `autoAccept`, the digits are in its log. You can turn them off afterwards.

### Ubuntu
 - Install dependencies: `sudo apt-get install --no-install-recommends libxcb-ewmh2 libxtst6 libxcb-ewmh2 libxcb1 libdbus-1-3`
 - Download `http-remote-pc-control.deb` from [releases](https://github.com/akoidan/http-remote-pc-control/releases).
 - Install the package: `sudo dpkg -i http-remote-pc-control.deb`
 - Start the service with the same user as the logged-in X session: `systemctl --user start http-remote-pc-control`
 - You will find the settings in `~/.config/http-remote-pc-control/config.json`
 - You will find OpenAPI documentation in `/usr/share/http-remote-pc-control/openapi.json`
 - To view logs, run: `journalctl --user -o cat -u http-remote-pc-control -f`

#### Arch Linux
 - Install the package with `yay` or `paru` from AUR: `yay -S http-remote-pc-control`
 - Start the service with the same user as the logged-in X session: `systemctl --user start http-remote-pc-control`
 - You will find the settings in `~/.config/http-remote-pc-control/config.json`
 - You will find OpenAPI documentation in `/usr/share/http-remote-pc-control/openapi.json`
 - To view logs, run: `journalctl --user -o cat -u http-remote-pc-control -f`

#### Other Linux Distributions
- You need an X11 server + XCB bindings (libX11, libXext, xcb-util-wm, xorg-setxkbmap)
- Download `http-remote-pc-control.elf` from [releases](https://github.com/akoidan/http-remote-pc-control/releases).
- Run: `chmod +x http-remote-pc-control.elf && ./http-remote-pc-control.elf`
- If you need a systemd unit, check [http-remote-pc-control.service](./packages/http-remote-pc-control.service)

#### Windows
 - Download `http-remote-pc-control.exe` from [releases](https://github.com/akoidan/http-remote-pc-control/releases).
 - If an antivirus deletes the file, you can allow it in **Virus & threat protection** → **Protection History** → Expand the recently blocked threat and allow it.
 - Run the executable. It asks for administrator rights by itself and opens in a new window.
 - If Windows antivirus complains about security, open **Virus & threat protection** → **Virus & threat protection settings** → **Exclusions** → **Add or remove exclusions** → **Add an exclusion**.
 - If it crashes, open PowerShell and run the executable from it; it's a CLI app.

#### Autostart on Windows
This program must be started as Administrator so it has permission to send keystrokes or move the mouse. Add a script to autostart in Windows with admin permissions. Replace the path with your http-remote-pc-control.exe.
Open admin powerhsell and insert this code (replace according comments)
```ps1
# Replace this path to where exe file is stored
$ProgramPath = "C:\Users\death\Downloads\app.exe"
# Any existing folder
$WorkingDir  = "C:\Users\death\Downloads"
$TaskName    = "RemotePcControl"

$Action  = New-ScheduledTaskAction -Execute $ProgramPath -WorkingDirectory $WorkingDir
$Trigger = New-ScheduledTaskTrigger -AtLogOn
$Principal = New-ScheduledTaskPrincipal -UserId "$env:USERNAME" -RunLevel Highest
# By default Windows stops a task after 3 days or on battery, and runs it with a low priority
$Settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -Priority 4

Register-ScheduledTask -TaskName $TaskName `
    -Action $Action `
    -Trigger $Trigger `
    -Principal $Principal `
    -Settings $Settings `
    -Force

```

## Client Example
You can call the API programmatically via HTTPS with the files from [Who can control this PC](#who-can-control-this-pc).
You can also find more example on [GitHub Pages](https://akoidan.github.io/http-remote-pc-control/)

```typescript
import {
  Agent,
  request,
} from 'https';
import { readFile } from 'fs/promises';

(async function main() {
  let data = '';
  const req = request({
    agent: new Agent({
      cert: await readFile('./my-script.crt', 'utf8'),
      key: await readFile('./my-script.key', 'utf8'),
      ca: await readFile('./https.crt', 'utf8'),
      rejectUnauthorized: true, // only trust https.crt
      checkServerIdentity: () => undefined, // its name is localhost
    }),
    port: 5000,
    host: 'localhost', // replace with remote IP
    protocol: 'https:',
    path: '/app/ping',
    method: 'GET',
    header: {
      'x-request-id': 'r2d2' // unique request ID, can be omitted
    },
  }, (res) => {
    let data = '';
    res.on('data', (chunk: string) => (data += chunk));
    res.on('end', () => {
      if (res.statusCode! < 400) {
        console.debug('.');
      } else {
        console.log(data)
      }
    });
    res.on('error', (error: Error) => console.error(error));
  });
})()
```

### NAT
hotkey-hub can connect from other networks without an open port: it uses [iroh](https://github.com/n0-computer/iroh) if the PC is addressed by its ID.
iroh's public servers help the PCs to find each other. The connection is direct if that's possible, otherwise encrypted data goes through their relay.
Other programs need a VPN or an open port.

### Help
The app allows minimal configuration. Check the following command for options:
```bash
./http-remote-pc-control --help
```

## Develop Locally
Check [CONTRIBUTING.md](CONTRIBUTING.md)
