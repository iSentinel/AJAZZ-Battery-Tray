# ajazz-linux

Battery monitor and dock clock sync for AJAZZ mice that use the
**8K dock / 2.4 GHz receiver** (USB `3151:5007`) on Linux.
There is no official AJAZZ software for Linux; this tool talks to the
dock for battery monitoring, clock and screen updates. Mouse settings
and factory reset are also available. They change the device.

Status: **first version.** Tested on 2026-12-13 with an AJ159 APEX and
its 8K dock on Debian 13 (kernel 6.12): battery over 2.4 GHz read
correctly (89-100%), dock clock set correctly, Bluetooth battery read
through BlueZ (100%). On 2026-12-18 an AJ179 APEX with its dock
answered the battery and `info` questions (see
`docs/AJ179_PROTOCOL.md`), on a USB cable too, and its dock clock
was set correctly. The dock screen, polling rate and DPI writes
also worked on the AJ179. On 2026-12-27 the AULA L99 keyboard
answered the battery question through its 2.4 GHz dongle (94%).

## What it does

| Feature | Connection | How |
|---|---|---|
| Mouse battery | 2.4 GHz dock | Sends `F7` request, reads report `05` |
| Dock screen clock | USB (dock) | Sends `28` message with local date and time |
| Mouse battery | Bluetooth | Reads the value Linux (BlueZ) already publishes |
| AULA L99 keyboard battery (opt-in) | 2.4 GHz dongle `05AC:024F` | Sends the battery question `20 01` on interface 3, reads the answer |

For a single battery query use `ajazz-linux battery`. Both tray and
daemon enable clock updates and low-charge screen changes by default.
Use `--no-clock --no-dock-charge` to suppress both automatic actions.
Explicit screen and clock commands remain separate. Setting changes
and reset require one interface. Reset only confirms transmission.
Poll intervals must be 1..2147483 seconds. Screen duration with
`--for` must be 1..86400 seconds. Omit it to keep the picture.

Known limits:
- When the mouse sleeps or loses the radio link, the dock reports
  "mouse offline" and the tool shows "unknown" instead of an old value.
  Move the mouse to wake it.
- Over Bluetooth the dock is not involved, so the clock is set only
  while the dock is plugged in by USB.

## Install

Requires Python 3.10+ and `systemd` (for `busctl`).

Easiest on Debian/Ubuntu: build and install the package. It also
installs the udev rule, the menu entry for the tray and the user
service file, so the manual steps below are not needed.

```sh
cd linux
sh packaging/build_deb.sh            # creates dist/ajazz-linux_<version>_all.deb
sudo apt install ./dist/ajazz-linux_*_all.deb
```

The same package is built by CI (artifact `ajazz-linux-deb`).
Without the package:

```sh
cd linux
pip install --user .
```

On Debian/Ubuntu the only dependency can also come from the system:
`sudo apt install python3-loguru`.

Allow your user to access the dock without `sudo`, then re-plug it.
The rule gives access to the logged-in desktop user and to members
of the `plugdev` group:

```sh
sudo cp udev/70-ajazz-dock.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
sudo udevadm trigger
```

## Use

```sh
ajazz-linux --help               # all commands and options
ajazz-linux list                 # show the dock interfaces found
ajazz-linux battery              # read battery once through the dock
ajazz-linux battery --bluetooth  # also show Bluetooth batteries
ajazz-linux battery --json       # values as JSON for scripts/status bars
ajazz-linux battery --aula-l99   # also the AULA L99 keyboard (dongle)
ajazz-linux tray --bluetooth     # tray icon (see below)
ajazz-linux app                  # application window (see below)
ajazz-linux sync-time            # set the dock clock to local time
ajazz-linux info --raw           # firmware, options, DPI (read only)
ajazz-linux -v battery           # same, with detailed messages
```

`--bluetooth NAME` keeps only Bluetooth devices whose name contains
`NAME`, for example `--bluetooth AJ159`.

`--aula-l99` (for `battery`, `tray`, `daemon` and `app`) also reads
the AULA L99 keyboard through its 2.4 GHz dongle. It is off by
default because other keyboards use the same USB IDs (`05AC:024F`);
it can also be turned on in the application window. Only the battery
question is sent, and only to the dongle's interface 3. The keyboard
answers only while it is in 2.4 GHz mode and awake; on the cable or
Bluetooth it shows "no answer". The udev rule gives access to that
one interface, so typing stays private.

`info` only asks questions (identity, firmware version, mouse
options, DPI table), in the same form as the official AJAZZ web
driver; it never changes a setting. The identity line names the
mouse model (AJ159 APEX or AJ179 APEX), so you can tell which mouse
answers even when two docks look the same. The AJ159 can answer on a USB
cable or through the 8K dock. Through the dock the tool first waits
until the dock says the answer is ready, then fetches it. `--raw`
prints the bytes so they can be studied.

`mouse` changes mouse settings (this writes to the mouse; reading
first, then checking the new value):

```sh
ajazz-linux mouse --rate 1000                  # polling rate in Hz
ajazz-linux mouse --dpi 400,800,1600 --stage 2 # DPI stages, stage in use
ajazz-linux mouse --reset                      # factory settings
```

Leave just one interface connected for a setting change. Through the
dock the mouse must be awake. Factory reset restores defaults and
does not verify them. The CLI has no second confirmation. Debounce,
double-click, sleep time, lift-off and profiles are not offered yet,
because it is not yet clear which bytes hold them.

`screen` draws on the 8K dock screen (this changes what the dock
shows). The screen is 128 x 128 pixels; pictures are centered unless
`--top`/`--left` are given.

```sh
ajazz-linux screen --text "90%"              # text (A-Z, 0-9, . : - + / % ! °)
ajazz-linux screen --text "CPU\nHOT" --color FF2020   # \n = new line
ajazz-linux screen --text "CI OK" --for 60   # show 60 s, then the clock
ajazz-linux screen --image logo.png          # picture file (needs PyQt6)
ajazz-linux screen --stats                   # processor, memory, temperature
ajazz-linux screen --clock                   # back to the dock's date and time
```

`--clock` is the official program's "Clear Screen": the dock shows a
progress bar for about 9 seconds and then its own date and time.
`--clear` uploads an all-black picture instead (the screen stays black
until `--clock`); `--fill` draws a test rectangle. `--text ... --for`
is handy in scripts, for example to show a build result or a mail
count for a minute. The dock shows a picture only while the mouse is
active over 2.4 GHz. The message format is the one the official AJAZZ
program uses (see `docs/AJ159_PROTOCOL.md`).

## Tray icon (KDE and other desktops)

```sh
sudo apt install python3-pyqt6        # or: pip install --user ".[tray]"
ajazz-linux tray --bluetooth AJ159
```

The icon shows the charge as a number on a colored badge or as a
battery filled to the charge (choose in the application window): green
above 20%, amber 11-20%, red 10% or less, gray when there is no fresh
value (then the number is the last charge the dock remembers, or "?").
Both looks read well on light and dark panels. Hover for all values.
The menu is short on purpose: the values, "Open application" and
"Quit"; a left click on the icon also opens the application window.
The tray also sets the dock clock like the `daemon` command and accepts
the same options. Do not run `tray` and the `daemon` service together:
both would poll and write the same history.

Only one program talks to a device at a time. The tray, the daemon,
the application window and every command lock the device file itself
(`/dev/hidrawN`) for the whole exchange: one battery read, one picture
upload, or a full setting change (read, write, read back). The lock
belongs to the device, so it works between a desktop session and an
SSH login, between users and for the Flatpak copy (it sees the same
`/dev`). If another program keeps the device busy for more than
10 seconds, nothing is sent and the action fails with "used by
another program". All messages of one exchange go through the same
locked file. Before sending, the tool asks that file which device it
is (AJAZZ vendor and product ID, command interface). If the device was
unplugged and something else now has its `/dev/hidrawN` name, nothing
is sent.

Warnings: a pop-up appears once when the charge drops to 50%, 25% and
10%, once when it is back to 100% after charging, and once when a
device stops answering or is unplugged. A
sleeping mouse is not reported as lost. After charging the warnings
start over. The `daemon` writes the same warnings to its log.

Language: the tray menu and pop-ups follow the desktop language
(English, Russian or Ukrainian; others fall back to English). To force
one, start it with e.g. `LANGUAGE=ru ajazz-linux tray`.

Charge on the dock screen (on by default, turn off in the application
window or with `--no-dock-charge`): below 10% the dock shows a large red "NN%" all
the time; from 10% to 25% a yellow "NN%" appears for about a minute
every 10 minutes, and the dock shows its date and time in between.
A picture is sent only when the number changes, because every upload
shows a short progress bar on the dock. Going back to the date and
time shows a progress bar of about 9 seconds. The number is visible
only while the mouse is active over 2.4 GHz.

History: every change of the charge is added to
`~/.local/state/ajazz-linux/history.csv` (columns `time`, `device`,
`percent`), both by the tray and by the `daemon`. The latest values
are also kept in `~/.local/state/ajazz-linux/state.json` for desktop
widgets. The menu shows the time of the last reading ("Updated
HH:MM:SS").

## Application window

```sh
ajazz-linux app --bluetooth AJ159     # or "Open application" in the tray
```

- **Battery**: every value with a guess of the time left (from the
  speed the charge dropped since the last charging), a chart of the
  last 7 days, "Refresh now", "Sync dock clock now" and the settings
  (low charge on the dock screen, AULA L99 keyboard, tray icon look).
  Settings are kept in `~/.config/ajazz-linux/settings.json`.
- **Dock screen**: text in any color (kept or shown for some seconds),
  a picture file, the computer load once or every minute, a pomodoro
  timer (minutes left, then "DONE") and "Back to date and time".
- **Mouse**: reads identity, firmware, options and DPI table; can
  change the polling rate and DPI stages or restore the factory
  settings. The UI asks first. Only rate and DPI are read back.

Start it automatically after login:

```sh
mkdir -p ~/.config/autostart
cp desktop/ajazz-linux-tray.desktop ~/.config/autostart/
```

## Plasma widget (KDE Plasma 6)

A small panel widget shows the charge that the tray or the `daemon`
writes to `state.json` (one of them must be running). Click it for all
values and an "Open application" button.

Every file says until when its values count as current: three poll
intervals plus one minute (4 minutes with the default 60 s). If the
tray or daemon stops, the file stays on disk but is not renewed; after
that time the widget turns gray, shows "?" and says "out of date"
(also in the tooltip). It shows the charge again as soon as the tray
or daemon writes a new file.

```sh
kpackagetool6 -t Plasma/Applet -i plasma/org.ajazz.battery   # install
kpackagetool6 -t Plasma/Applet -u plasma/org.ajazz.battery   # update
```

Then right-click the panel, "Add Widgets...", and pick "AJAZZ Battery".

## Other distributions

- **Arch Linux (AUR style)**: `cd packaging/aur && makepkg -si` builds
  the newest code from GitHub with the udev rule, menu entries,
  service and Plasma widget.
- **Flatpak**: see the comments at the top of
  `packaging/flatpak/io.github.isentinel.AjazzLinux.yml`. The udev rule
  still has to be installed on the system once.

## Run in the background

The `daemon` command reads the battery every 60 seconds, sets the dock
clock when the dock is plugged in and every 5 minutes after that.

```sh
mkdir -p ~/.config/systemd/user
cp systemd/ajazz-linux.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now ajazz-linux
journalctl --user -u ajazz-linux -f   # watch the messages
```

Options: `--interval SECONDS`, `--clock-interval SECONDS`,
`--no-clock` (never touch the clock), `--bluetooth [NAME]`,
`--no-dock-charge` (never draw a low charge on the dock screen, see
above).
Edit `ExecStart` in the service file to change them.

## Troubleshooting

- **"Dock not found"**: check `lsusb | grep 3151`, install the udev
  rule and re-plug the dock.
- **Battery "unknown"**: wake the mouse (move it) and try again.
  Run with `-v` to see the raw answer and the reason.
- **No Bluetooth line**: check that the mouse is paired and connected
  (`bluetoothctl info`) and that "Battery Percentage" is listed there.
  While the mouse is on Bluetooth, the 2.4 GHz line shows "unknown"
  with the last charge the dock remembers.
- **Permission denied**: the udev rule is missing or the dock was not
  re-plugged after installing it.

## Development

```sh
cd linux
python -m unittest discover -s tests -v
python -m flake8 --max-line-length 79 ajazz_linux tests
```

Code layout:

- `ajazz_linux/protocol.py`: message layouts and the safety check.
- `ajazz_linux/hidraw.py`: finding the dock and Linux `hidraw` access.
- `ajazz_linux/dock.py`: battery and clock actions.
- `ajazz_linux/device_info.py`: read-only device information.
- `ajazz_linux/screen.py`: pictures on the dock screen.
- `ajazz_linux/font.py`: 5 x 7 dot font for the dock screen.
- `ajazz_linux/image.py`: picture files for the dock screen (PyQt6).
- `ajazz_linux/system_stats.py`: processor, memory, temperature.
- `ajazz_linux/battery_stats.py`: time-left guess from the history.
- `ajazz_linux/config.py`: settings file.
- `ajazz_linux/mouse_settings.py`: polling rate, DPI, factory reset.
- `ajazz_linux/app.py`, `app_battery.py`, `app_dock.py`,
  `app_mouse.py`: application window (PyQt6).
- `ajazz_linux/dock_charge.py`: low charge on the dock screen.
- `ajazz_linux/bluetooth.py`: Bluetooth battery from BlueZ.
- `ajazz_linux/alerts.py`: when to warn about low battery or a lost device.
- `ajazz_linux/history.py`: battery history CSV file.
- `ajazz_linux/i18n.py`: tray texts in English, Russian, Ukrainian.
- `ajazz_linux/daemon.py`: one polling round and the background loop.
- `ajazz_linux/tray.py`: tray icon (PyQt6).
- `ajazz_linux/cli.py`: command line options and help.
