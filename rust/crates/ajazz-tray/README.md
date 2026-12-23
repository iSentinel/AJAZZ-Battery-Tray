# ajazz-tray (experimental tray icon, Windows only)

Status: EXPERIMENT. It does not replace the AJAZZ Battery Tray app. It
exists to try a tray program built on the shared Rust core. Nobody has
tested it on a real desktop yet, so expect rough edges and please report
what you see.

## What it does

- Shows a small square in the Windows tray with the battery number of
  the AJAZZ APEX mouse (through the 2.4 GHz dock `3151:5007` or a cable,
  `3151:4026`).
- Green above 25 %, orange from 11 to 25 %, red at 10 % and below.
- Gray number: a "last known" value, for example while the mouse sleeps.
  Gray `--`: no value (no dock found, or nothing read yet).
- Reads the battery every 30 seconds in the background.
- Hover over the icon to see one line per device.
- Right-click (or left-click) for the menu: device lines, "Also read
  AULA L99 keyboard", "Refresh now" and "Quit".
- AULA L99 keyboard (2.4 GHz dongle `05AC:024F`): tick "Also read AULA
  L99 keyboard" in the menu. It is off at every start, because other
  AULA keyboards use the same USB IDs and were not tested. With several
  devices the icon shows the lowest fresh value; the tooltip and the
  menu list all of them.

It sends only the battery status requests, the same ones the existing
apps send, and changes no setting of the mouse. It writes no files, uses
no network and shows no serial numbers.

## Not there yet

No low battery pop-ups, no settings window (the AULA switch is not
remembered), no start with Windows, English texts only.

## How to try it

1. Download `ajazz-cli-windows-x64-experimental` from the latest run of
   the "Test experimental Rust core" workflow on GitHub (Actions tab,
   section "Artifacts") and unpack it.
2. Quit the AJAZZ Battery Tray app and the vendor software first: only
   one program at a time should talk to the dock.
3. Double-click `ajazz-tray.exe`. No window opens; look for a new square
   icon in the tray (it may be hidden behind the `^` arrow).
4. To close it, use "Quit" in its menu.

Windows may warn about an unknown publisher because test builds are not
signed.

If the icon shows `--` although the mouse works, run
`ajazz.exe battery --verbose` from the same folder and send the output.

## Build it yourself

From the `rust/` folder on Windows (Rust from <https://rustup.rs>):

```sh
cargo build -p ajazz-tray --release
# result: target/release/ajazz-tray.exe
```

On other systems the program builds but only prints that it is for
Windows. Its display rules are tested everywhere with `cargo test -p ajazz-tray`.
