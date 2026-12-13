# ajazz-linux

Battery monitor and dock clock sync for AJAZZ mice that use the
**8K dock / 2.4 GHz receiver** (USB `3151:5007`) on Linux.
There is no official AJAZZ software for Linux; this tool talks to the
dock with the same two messages as the Windows and macOS versions of
AJAZZ Battery Tray.

Status: **first version, not yet tested on real hardware.**
Target device for the first test: AJ159 APEX on KDE.

## What it does

| Feature | Connection | How |
|---|---|---|
| Mouse battery | 2.4 GHz dock | Sends `F7` request, reads report `05` |
| Dock screen clock | USB (dock) | Sends `28` message with local date and time |
| Mouse battery | Bluetooth | Reads the value Linux (BlueZ) already publishes |

Nothing else is ever sent. A built-in check refuses any other message,
so the tool cannot change mouse settings or firmware.

Known limits:
- The battery value of the AJ159 through the shared dock has so far
  read as zero on Windows; the tool then shows "unknown" instead of
  guessing a number.
- The clock message has not yet been confirmed on a physical dock.
- Over Bluetooth the dock is not involved, so the clock is set only
  while the dock is plugged in by USB.

## Install

Requires Python 3.10+ and `systemd` (for `busctl`).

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
ajazz-linux sync-time            # set the dock clock to local time
ajazz-linux -v battery           # same, with detailed messages
```

`--bluetooth NAME` keeps only Bluetooth devices whose name contains
`NAME`, for example `--bluetooth AJ159`.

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
`--no-clock` (never touch the clock), `--bluetooth [NAME]`.
Edit `ExecStart` in the service file to change them.

## Troubleshooting

- **"Dock not found"**: check `lsusb | grep 3151`, install the udev
  rule and re-plug the dock.
- **Battery "unknown"**: wake the mouse (move it) and try again.
  Run with `-v` to see the raw answer and the reason.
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
- `ajazz_linux/bluetooth.py`: Bluetooth battery from BlueZ.
- `ajazz_linux/daemon.py`: background loop.
- `ajazz_linux/cli.py`: command line options and help.
