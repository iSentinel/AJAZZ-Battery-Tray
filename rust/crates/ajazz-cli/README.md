# ajazz (experimental command line tool)

Status: EXPERIMENT, for testing on real hardware. It does not replace the
tray apps and is not a release.

What it can do:

- `ajazz list`: show connected AJAZZ HID interfaces. Sends nothing.
- `ajazz battery`: read the battery level through a 2.4 GHz dock
  (`3151:5007`) or from a mouse on a cable (`3151:4026`).
- `ajazz battery --aula-l99`: also read the battery of an AULA L99
  keyboard through its 2.4 GHz dongle (`05AC:024F`, interface 3).
- `ajazz watch`: keep reading and print a line only when something
  changes (level, mouse asleep, receiver unplugged, low battery).
- `ajazz sync-time`: set the clock on the screen of the 8K dock
  (`3151:5007`) to this computer's local time.
- `ajazz dock-screen charge`: read the battery once and show the
  number on the dock screen; `ajazz dock-screen clock` brings the
  dock's own date and time back.
- `ajazz decode` / `ajazz replay`: explain saved reply bytes. These never
  open a device.

Safety: `sync-time` and `dock-screen` are the only commands that change
something on a device, and only what the dock screen shows. `dock-screen`
sends the picture upload of the official program (header `A5`, data
frames `25`) and its "Clear Screen" message (`AC`), the same ones the
Linux app sends; the picture data goes out only after the dock accepted
the header. Not yet tried on hardware from this tool.

`sync-time` sets the dock clock (message `00 28 ... D7` plus date and
time, the same one the Windows and Linux apps send). The dock gives no
confirmation, so check its screen; a dock plugged in less than two
seconds ago may ignore the message. Not yet tried on hardware from this
tool.

`battery` and `watch` send only the battery status request (`00 F7 00 ...`),
the same one the Windows, macOS and Linux tray apps send. It changes no
setting. With `--aula-l99` it also sends the one battery query of the
AULA L99 dongle (`00 20 01 00 ... 21`), the same one the Windows tray app
sends. Use that option only with an L99: other AULA keyboards share the
same IDs and were not tested. No other command can be sent by this tool. Serial numbers and
device paths are never printed.

## Get the program

Ready-made test builds are attached to each run of the
"Test experimental Rust core" workflow on GitHub (Actions tab, open the
latest run, section "Artifacts"):

| Artifact | For |
| --- | --- |
| `ajazz-cli-windows-x64-experimental` | Windows 10/11, 64-bit: `ajazz.exe` |
| `ajazz-cli-macos-intel-10.13-experimental` | Intel Mac, macOS 10.13 High Sierra or newer: `ajazz` |

Or build it yourself from the `rust/` folder (Rust from <https://rustup.rs>;
on Linux also `sudo apt install libudev-dev`):

```sh
cargo build -p ajazz-cli --release
# result: target/release/ajazz (ajazz.exe on Windows)
```

## Testing a real mouse

1. Quit the AJAZZ Battery Tray app and the vendor software, so only one
   program talks to the dock.
2. Wake the mouse (move it), then run in a terminal:

   Windows (PowerShell, in the folder with `ajazz.exe`):

   ```powershell
   .\ajazz.exe list
   .\ajazz.exe battery --verbose
   ```

   macOS (Terminal, in the folder with `ajazz`):

   ```sh
   chmod +x ajazz
   xattr -d com.apple.quarantine ajazz   # only if macOS blocks the download
   ./ajazz list
   ./ajazz battery --verbose
   ```

3. If `list` shows no battery interface, or a model does not work, run
   `ajazz diagnose > report.txt` and send the file. It holds the vendor
   and product ID, USB revision and connection type of every AJAZZ
   interface and the battery replies of supported docks, which is what
   is needed to add a new mouse model.

4. If the dock is found but the charge is shown as a zero field, close
   the tray app and the vendor program, wake the mouse and run
   `ajazz battery --repeat --verbose`. It asks the dock in rounds one
   second apart, up to 20 rounds of two requests each, and shows every
   reply. The vendor driver also asks about once a second.

Linux needs read/write access to the dock's `hidraw` node (the udev rule
from `linux/README.md`, or run with `sudo` for a one-off test).

## Commands

| Command | What it does |
| --- | --- |
| `ajazz list [--all]` | Show AJAZZ HID interfaces (vendors `3151` and `7768`) and mark the battery interface. Models that are known but not tested (receivers from the vendor driver's list, the AJ159 NearLink) are marked "nothing is sent". `--all` shows every HID device. |
| `ajazz diagnose [--all] [--aula-l99]` | Print a report for support: the same list with USB revision, connection type and maker, the battery replies of supported docks and cabled mice, and the connected models without support. With `--aula-l99` an AULA L99 keyboard dongle is asked too. Nothing is sent to a model that is not supported. Works with no device connected too. |
| `ajazz battery [--verbose] [--repeat] [--aula-l99]` | Ask every supported dock or cabled mouse for the battery level. `--verbose` also prints each reply (first 12 bytes) and how it was decoded. `--repeat` asks a 2.4 GHz dock again while it answers with a zero charge: up to 20 rounds one second apart, two requests per round (40 requests at most). It stops at the first value, error or other reply. A cabled mouse is always asked once. `--aula-l99` also asks an AULA L99 dongle; when there is no reply, press a key and try again. The dongle can also reply while the keyboard is switched off, so the value can be an older one, and it does not tell whether the keyboard is being charged. With `--verbose` the values of the first 12 bytes of its battery reply are shown, and for the bytes after them only the positions of those that are not zero, counted from 0; bytes of any other report from the dongle are never printed. |
| `ajazz battery --json [--aula-l99]` | The same reading as one line of JSON for scripts: `{"devices":[{"name":"2.4 GHz dock 3151:5007 #1","state":"fresh","percent":57}]}`. `state` is `fresh` (reported by the receiver now; see `--aula-l99` above for its limit), `cached` (an older value of a sleeping mouse), `unknown` or `disconnected`; `percent` is `null` for the last two. The exit code is 0 only when every device gave a fresh value. No serial numbers, device paths or reply bytes are printed. |
| `ajazz watch [--interval SECONDS] [--count N]` | Read the battery again and again and print only changes: new level, "last known" value while the mouse sleeps, receiver unplugged (after two readings in a row), low battery below 50, 25 and 10 %. `--interval` is 15, 30 (default), 60 or 120 seconds. `--count` stops after N readings; without it, stop with Ctrl+C. Always exits with 0 when it stops by `--count`. |
| `ajazz decode --device <DEVICE> <HEX BYTES...>` | Decode one saved reply, e.g. `05 00 00 49`. Spaces between bytes are optional. |
| `ajazz replay --device <DEVICE> <FILE \| ->` | Decode one reply per line from a file, or from standard input with `-`. Empty lines and lines starting with `#` are skipped. |
| `ajazz history <FILE>` | Sum up a battery history file written by the tray (folder `history` next to its settings file): number of lines, first and last time, last state and how fast the charge went down lately (percent per hour and hours left). There is an estimate only for at least 30 minutes of measurements in a row that lost 3 percent or more. Reads the file only. |
| `ajazz --help`, `ajazz --version` | Show help or version. |

Devices for `decode` and `replay`: `apex` (AJAZZ APEX receiver) and
`aula-l99` (AULA L99 2.4 GHz dongle).

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Every reply gave a trusted battery value (`list`: a battery interface was found). |
| 1 | Wrong arguments, unreadable file, bad hex text, or no replies in the input. |
| 2 | At least one reply gave no trusted battery value (for example the mouse is asleep). |
| 3 | The result could not be written (closed pipe, full disk). The report may be missing or incomplete. |
| 4 | No supported receiver was found, or the HID system could not be used. |

Errors go to standard error; results go to standard output. Reply bytes
must be ASCII hex digits only: signs such as `+9` or prefixes such as
`0x` are refused with exit code 1.

## Example output

```text
$ ajazz list
3151:5007  usage 0001:0006  interface  0  AJAZZ 2.4G 8K
3151:5007  usage FFFF:0002  interface  2  AJAZZ 2.4G 8K  <- battery interface (2.4 GHz dock)
2 interface(s) shown

$ ajazz battery --verbose
2.4 GHz dock (3151:5007): battery 90%
  request 65 bytes, read as report 05: 05 00 00 5A 01 00 01 02 00 00 00 00 -> battery 90% (F7 mouse status)
```

A sleeping mouse gives exit code 2 and a line such as
`F7 mouse: asleep or offline; last known 99%`: the old value is shown only
as a remembered one, never as a fresh reading.

The output is plain text for people and may change between versions;
a stable machine-readable (JSON) form is not part of this step.

## Not tested yet

The device commands are checked with a fake device in the automatic
tests. They have not been run on a real dock by the author. Reading on
Windows, on macOS 10.13 and on newer macOS each needs a run on real
hardware before anything is built on top of them.
