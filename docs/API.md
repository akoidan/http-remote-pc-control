<!-- Generated from the Rust code by `cargo run -p api --example docs`, don't edit it. -->
# HTTP API

Every request needs a client certificate with a paired key, only `/connect` is open to everybody. Any request can have an `x-request-id` header, the logs show it.

Errors look like `{"message": "...", "error": "Bad Request", "statusCode": 400}`. For wrong input `message` is a list.

## Connect

### POST /connect
Asks to pair with this PC

**Body:**

| Field | Type | Default | Description |
|---|---|---|---|
| `name` | string, `^[A-Za-z0-9_-]{1,64}$` | required | Name of the PC that wants to control this one. Its public key is saved with this name |

**Answer:**

| Field | Type | Default | Description |
|---|---|---|---|
| `oneTimePassword` | boolean | required | This PC shows 6 digits now. Call /connect/password before /connect/accept |

### POST /connect/password
Exchanges messages to check the one-time password without sending it

**Body:**

| Field | Type | Default | Description |
|---|---|---|---|
| `message` | string | required | Bytes as hex |

**Answer:**

| Field | Type | Default | Description |
|---|---|---|---|
| `message` | string | required | Bytes as hex |

### POST /connect/accept
Waits until the user of this PC accepts, up to a minute. Then the client can use all endpoints

**Body:**

| Field | Type | Default | Description |
|---|---|---|---|
| `proof` | string |  | Proof that the client knows the one-time password, as hex. Only if it's needed |

**Answer:**

| Field | Type | Default | Description |
|---|---|---|---|
| `id` | string | required | ID of this PC |
| `publicKey` | string | required | Permanent public key of this PC in the PEM format. The client should save it and refuse all others |
| `proof` | string |  | Proof that this PC knows the one-time password, as hex. Only if it was needed |

## App

### GET /app/ping
Pings this client to test whether it's working

**Answer:**

| Field | Type | Default | Description |
|---|---|---|---|
| `status` | `ok` | required | Ping status |
| `version` | string | required | Application version |

## Keyboard

### POST /keyboard/key-press
Press one or more keys

**Body:**

| Field | Type | Default | Description |
|---|---|---|---|
| `keys` | list of [key](#keys), at least 1 | required |  |
| `duration` | number, at least 50 | `50` | Duration of key beeing presssed |
| `holdKeys` | list of [key](#keys) |  |  |

### POST /keyboard/type-text
Type text

**Body:**

| Field | Type | Default | Description |
|---|---|---|---|
| `text` | string | required |  |
| `keyDelay` | number | `0` | A delay between keystrokes in milliseconds. By default type as fast as possible |
| `keyDelayDeviation` | number, 0..1 | `0` | Deviation for randomness of delay. Final delay = delay ± (delay * deviation). E.g if keyDelay = 100 and deviation = 0.2. Then value would be 80-120ms |

### POST /keyboard/set-layout
Change keyboard layout

**Body:**

| Field | Type | Default | Description |
|---|---|---|---|
| `layout` | [layout](#layouts) | required | Keyboard layout |

## Mouse

### GET /mouse/position
Returns X,Y of current mouse position, absolute to all monitors

**Answer:**

| Field | Type | Default | Description |
|---|---|---|---|
| `x` | number | required | X coordinate to move mouse to |
| `y` | number | required | Y coordinate to move mouse to |

### POST /mouse/move-left-click
Instantly moves mouse to the position and performs a left click there

**Body:**

| Field | Type | Default | Description |
|---|---|---|---|
| `x` | number | required | X coordinate to move mouse to |
| `y` | number | required | Y coordinate to move mouse to |

### POST /mouse/move
Mouse move to the point, absolute coordinate for all monitors

**Body:**

| Field | Type | Default | Description |
|---|---|---|---|
| `x` | number | required | X coordinate to move mouse to |
| `y` | number | required | Y coordinate to move mouse to |

### POST /mouse/move-human
Moves mouse in a human pattern with time

**Body:**

| Field | Type | Default | Description |
|---|---|---|---|
| `destinationRandomX` | integer, at least 0 | `0` | Maximum random offset in pixels from the target X coordinate. Adds natural imprecision to final position. |
| `destinationRandomY` | integer, at least 0 | `0` | Maximum random offset in pixels from the target Y coordinate. Adds natural imprecision to final position. |
| `delayBetweenIterations` | integer, 1..999 | `5` | Base delay between movements in milliseconds. Actual delay will vary randomly between 80% and 120% of this value. |
| `pixelsPerIteration` | integer, 5..200 | `50` | Approximate number of pixels between movement updates. Lower values make movement smoother but slower. |
| `curveIntensity` | number, 0.1..1 | `0.3` | Base intensity of the curve. 0.1 is nearly straight, 1.0 allows for significant curves. |
| `curveIntensityDeviation` | number, 0..0.5 | `0.2` | Amount of random variation in curve intensity. 0 = no variation, 0.5 = ±50% variation |
| `x` | number | required | X coordinate to move mouse to |
| `y` | number | required | Y coordinate to move mouse to |

### POST /mouse/click
Click mouse on the current position

**Body:**

| Field | Type | Default | Description |
|---|---|---|---|
| `button` | `LEFT`, `RIGHT`, `MIDDLE` | `"LEFT"` | Mouse button |

### POST /mouse/scroll
Turns the mouse wheel on the current position

**Body:**

| Field | Type | Default | Description |
|---|---|---|---|
| `direction` | `UP`, `DOWN`, `LEFT`, `RIGHT` | required | Where the page goes. Not every program can scroll to the left and right |
| `steps` | integer, 1..100 | `1` | Notches of the wheel, usually 3 lines each |

## Window

### GET /window/by-wid/{wid}
Gets window information about specified window

| Parameter | Type | Description |
|---|---|---|
| `wid` | number |  |

**Answer:**

| Field | Type | Default | Description |
|---|---|---|---|
| `title` | string | required | Window title |
| `wid` | number | required | Target window handle (HWND as number) |
| `pid` | number |  | Process ID of the active window |
| `path` | string |  | Absolute path to the process executable for the active window |
| `bounds` | object | required | Rectangle bounds for a window |
| `bounds.x` | number | required | Left position in screen coordinates (pixels) |
| `bounds.y` | number | required | Top position in screen coordinates (pixels) |
| `bounds.width` | number | required | Window width in pixels |
| `bounds.height` | number | required | Window height in pixels |
| `opacity` | number, 0..1 | required | Opacity value in range 0..1 where 1 is fully opaque |
| `parentWid` | number | required | Parent window id |

### PATCH /window/by-wid/{wid}
Set window properties

| Parameter | Type | Description |
|---|---|---|
| `wid` | number |  |

**Body:**

| Field | Type | Default | Description |
|---|---|---|---|
| `bounds` | object |  | Rectangle bounds for a window |
| `bounds.x` | number | required | Left position in screen coordinates (pixels) |
| `bounds.y` | number | required | Top position in screen coordinates (pixels) |
| `bounds.width` | number | required | Window width in pixels |
| `bounds.height` | number | required | Window height in pixels |
| `state` | `show`, `hide`, `minimize`, `restore`, `maximize` |  | Action to apply: show | hide | minimize | restore | maximize |
| `opacity` | number, 0..1 |  | Opacity value in range 0..1 where 1 is fully opaque |

### GET /window/active
Gets information about active window

**Answer:**

| Field | Type | Default | Description |
|---|---|---|---|
| `title` | string | required | Window title |
| `wid` | number | required | Target window handle (HWND as number) |
| `pid` | number |  | Process ID of the active window |
| `path` | string |  | Absolute path to the process executable for the active window |
| `bounds` | object | required | Rectangle bounds for a window |
| `bounds.x` | number | required | Left position in screen coordinates (pixels) |
| `bounds.y` | number | required | Top position in screen coordinates (pixels) |
| `bounds.width` | number | required | Window width in pixels |
| `bounds.height` | number | required | Window height in pixels |
| `opacity` | number, 0..1 | required | Opacity value in range 0..1 where 1 is fully opaque |
| `parentWid` | number | required | Parent window id |

### POST /window/by-wid/{wid}/focus
Focuses (brings to foreground) a window by its id

| Parameter | Type | Description |
|---|---|---|
| `wid` | number |  |

## Monitor

### GET /monitor
List monitors

**Answer:** list of number

### GET /monitor/{mid}/info
Get monitor info

| Parameter | Type | Description |
|---|---|---|
| `mid` | number |  |

**Answer:**

| Field | Type | Default | Description |
|---|---|---|---|
| `bounds` | object | required | Full monitor bounds |
| `bounds.x` | number | required | Left position in screen coordinates (pixels) |
| `bounds.y` | number | required | Top position in screen coordinates (pixels) |
| `bounds.width` | number | required | Monitor width in pixels |
| `bounds.height` | number | required | Monitor height in pixels |
| `workArea` | object | required | Usable desktop area excluding taskbar/docks |
| `workArea.x` | number | required | Left position in screen coordinates (pixels) |
| `workArea.y` | number | required | Top position in screen coordinates (pixels) |
| `workArea.width` | number | required | Monitor width in pixels |
| `workArea.height` | number | required | Monitor height in pixels |
| `scale` | number | required | Monitor scale factor |
| `isPrimary` | boolean | required | True if this is the primary display |

## Screen

### GET /screenshot
Image of a monitor or a window. One pixel is one pixel of a mouse position, also on Retina displays. On Linux a window is captured with everything that covers it, on other systems without

| Parameter | Type | Description |
|---|---|---|
| `mid` | number | Id of a monitor. Without it and `wid` it's the main one |
| `wid` | number | Id of a window, instead of a monitor |
| `x` | integer, at least 0 | Left side of the area, counted from the left side of the monitor or window. Default 0 |
| `y` | integer, at least 0 | Top of the area, counted from the top of the monitor or window. Default 0 |
| `width` | integer, at least 1 | Width of the area. By default everything to the right side |
| `height` | integer, at least 1 | Height of the area. By default everything to the bottom |

**Answer:** `image/png`

## Clipboard

### GET /clipboard
Returns the copied text

**Answer:**

| Field | Type | Default | Description |
|---|---|---|---|
| `text` | string | required | Empty if nothing is copied, or if it isn't a text |

### PUT /clipboard
Copies a text, up to 2 MB

**Body:**

| Field | Type | Default | Description |
|---|---|---|---|
| `text` | string | required | Empty if nothing is copied, or if it isn't a text |

## Process

### GET /process/{pid}
Gets process information along with windows attached to it

| Parameter | Type | Description |
|---|---|---|
| `pid` | number |  |

**Answer:**

| Field | Type | Default | Description |
|---|---|---|---|
| `pid` | number | required | Process ID |
| `parentPid` | number | required | Parent process ID |
| `threadCount` | number | required | Total threads count created by this process |
| `path` | string | required | Executable file path |
| `isElevated` | boolean | required | Whether proces has admin permissions |
| `memory` | object | required | Process information |
| `memory.workingSetSize` | number | required | Current amount of memory used by the process in Bytes. This is actual memory currently resident in RAM that belongs to this process |
| `memory.peakWorkingSetSize` | number | required | Maximum Amount of physical Ram the process has ever used |
| `memory.privateUsage` | number | required | Memory that is private to this process (not shareable with other processes). E.g. heap/stacks |
| `memory.pageFileUsage` | number | required | Total virtual memory used by the process (including paged to disk) |
| `times` | object | required | Process information. TotalCPU time = kernelTime + userTime |
| `times.creationTime` | number | required | 100-nanoseconds since 1601-01-01 (Windows FILETIME format) |
| `times.kernelTime` | number | required | Total time the process has spent executing in kernel mode (100-nanoseconds) |
| `times.userTime` | number | required | Total time the process has spend executing in user mode |
| `wids` | list of number | required | List of all windows id of the process |

### DELETE /process/{pid}
Kill process by PID

| Parameter | Type | Description |
|---|---|---|
| `pid` | number |  |

### GET /process
Searches procceses with specified executable name. Returns list of process ids

| Parameter | Type | Description |
|---|---|---|
| `name` | string, `^[a-zA-Z0-9._ -]+$` | Process name. Allows only specific symbols due to security reasons |

**Answer:** list of number

### POST /process
Launches an application

**Body:**

| Field | Type | Default | Description |
|---|---|---|---|
| `path` | string | required | Path to executable |
| `arguments` | list of string | `[]` | Command line arguments |
| `waitTillFinish` | boolean | `false` | If set to true, after this timeout if process not finished error will be thrown. |
| `waitTimeout` | number | `300` | Blocks current request execution for this time in miliseconds. If waitTillFinish = false awaits this timeout before getting process id. If waitTillFinish = true awaits maximum of this timeout to allow process to finish. If process failed to finish before it, throws error. |
| `returnOutput` | boolean | `false` | Returns the exit code and what the program has printed. Waits for it like `waitTillFinish`, so `waitTimeout` has to be long enough. Other exit codes than 0 aren't an error then |

**Answer:**

| Field | Type | Default | Description |
|---|---|---|---|
| `pid` | number | required | Process ID |
| `exitCode` | integer |  | Only with `returnOutput`. Missing if the program was killed by a signal |
| `output` | string |  | What the program has printed, normal text and errors. Only with `returnOutput`, and not more than 1 MB |

### DELETE /process
Kill process by name

| Parameter | Type | Description |
|---|---|---|
| `name` | string, `^[a-zA-Z0-9._ -]+$` | Process name. Allows only specific symbols due to security reasons |

## File

### GET /file
Returns the content of a file. A folder is returned as multipart/form-data with all files in it, and also in its subfolders. Each part has a name like town/a.txt, for an empty folder it ends with /

| Parameter | Type | Description |
|---|---|---|
| `path` | string | File or folder. Full path on this PC, e.g. C:/games/a.txt or /home/me/a.txt. Any other path, e.g. maps/a.txt, is inside of the Downloads folder |

**Answer:** `application/octet-stream` or `multipart/form-data`

### POST /file
Saves files on this PC. If one fails, the ones before it are kept

| Parameter | Type | Description |
|---|---|---|
| `overwrite` | boolean | Replaces files that already exist. Without it they are an error |

**Body (multipart/form-data):**

| Field | Type | Default | Description |
|---|---|---|---|
| `files` | list of file, at least 1 | required | One or more files. The file name of each part is a full path on this PC, e.g. C:/games/maps/a.txt or /home/me/maps/a.txt. Any other path, e.g. maps/a.txt, is inside of the Downloads folder. Missing folders are created. A path that ends with / only creates the folder. The names of the parts don't matter |

**Headers of each file:**

| Header | Type | Description |
|---|---|---|
| `x-file-mode` | string, `^[0-7]{3,4}$` | Permissions like in chmod, e.g. 755. Only for Linux and macOS |
| `x-file-user` | string | Name of the user who will own the file and the folders created for it. By default it's the user who runs this app. On Linux and macOS only root can choose another one |

**Answer:** list of

| Field | Type | Default | Description |
|---|---|---|---|
| `path` | string | required | Full path on this PC |
| `size` | number | required | Size in bytes |

### GET /file/list
Files and folders in a folder, sorted by name

| Parameter | Type | Description |
|---|---|---|
| `path` | string | Folder on this PC, with the same rules as for a file. Without it it's the Downloads folder |

**Answer:** list of

| Field | Type | Default | Description |
|---|---|---|---|
| `name` | string | required |  |
| `isFolder` | boolean | required |  |
| `size` | number | required | Size in bytes, 0 for a folder |
| `modified` | number | required | Time of the last change, in milliseconds since 1970-01-01 |

## Keys
`a` `b` `c` `d` `e` `f` `g` `h` `i` `j` `k` `l` `m` `n` `o` `p` `q` `r` `s` `t` `u` `v` `w` `x` `y` `z` `0` `1` `2` `3` `4` `5` `6` `7` `8` `9` `f1` `f2` `f3` `f4` `f5` `f6` `f7` `f8` `f9` `f10` `f11` `f12` `f13` `f14` `f15` `f16` `f17` `f18` `f19` `f20` `f21` `f22` `f23` `f24` `backspace` `delete` `return` `enter` `tab` `escape` `space` `insert` `print_screen` `home` `end` `page_up` `page_down` `up` `down` `left` `right` `caps_lock` `num_lock` `scroll_lock` `add` `subtract` `multiply` `divide` `clear` `numpad_0` `numpad_1` `numpad_2` `numpad_3` `numpad_4` `numpad_5` `numpad_6` `numpad_7` `numpad_8` `numpad_9` `numpad_decimal` `,` `.` `/` `;` `'` `[` `]` `\` `-` `=` `` ` `` `audio_mute` `audio_vol_down` `audio_vol_up` `audio_play` `audio_stop` `audio_pause` `audio_prev` `audio_next` `audio_rewind` `audio_forward` `audio_repeat` `audio_random` `lights_mon_up` `lights_mon_down` `lights_kbd_toggle` `lights_kbd_up` `lights_kbd_down` `menu` `pause` `control` `right_control` `alt` `right_alt` `shift` `right_shift` `meta` `right_meta` `win` `right_win` `cmd` `right_cmd` `fn`

## Layouts
`us` `en` `gb` `au` `nz` `ie` `za` `de` `at` `ch` `li` `fr` `be` `lu` `mc` `es` `mx` `cl` `ve` `pe` `ec` `uy` `py` `bo` `it` `sm` `va` `pt` `nl` `sr` `no` `dk` `fi` `is` `pl` `cz` `sk` `hu` `hr` `ba` `rs` `me` `mk` `bg` `ro` `md` `ee` `lv` `lt` `mt` `tr` `az` `ru` `by` `ua` `kz` `kg` `tj` `uz` `tm` `mn` `gr` `ar` `ae` `bh` `dz` `eg` `iq` `jo` `kw` `ly` `ma` `om` `qa` `sa` `sy` `tn` `ye` `fa` `ir` `ur` `pk` `il` `he` `cn` `zh` `tw` `hk` `mo` `jp` `ja` `kr` `ko` `th` `vn` `vi` `kh` `km` `lo` `my` `ms` `id` `ph` `tl` `sg` `bn` `bd` `hi` `in` `ta` `te` `ml` `kn` `gu` `or` `pa` `as` `ne` `si` `lk` `mm` `am` `et` `sw` `ke` `tz` `zu` `xh` `af` `ha` `ng` `sn` `bf` `ci` `gn` `td` `cf` `cm` `cg` `cd` `mg` `dj` `eo` `la` `eu` `ca` `gl` `cy` `ga` `gd` `br` `oc` `co` `sc` `fur` `rm` `lb` `fo` `kl` `se` `smj` `sma` `smn` `sms`
