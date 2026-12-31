# ajazz-tray (experimental tray icon for Windows, macOS and Linux)

Status: EXPERIMENT, not released yet. It is meant to take the place of
the AJAZZ Battery Tray app on Windows; its setup program removes that app.
Tried on real computers so far:

- Windows, 2026-12-23: an early version showed the mouse and the keyboard,
  kept its settings and notified when the receiver was unplugged.
- Debian with KDE, 2026-12-24: the tray and the panel on the dock with a
  white AJ159; the mouse model is shown in the menu and on the dock.

The setup program, and notifications in the name of "AJAZZ Battery Tray"
instead of "Windows PowerShell", were not tried on a real desktop yet.
Please report what you see.

## What it does

- Shows a small square in the Windows tray with the battery number of
  the AJAZZ APEX mouse (through the 2.4 GHz dock `3151:5007` or a cable,
  `3151:4026`).
- Green above 25 %, orange from 11 to 25 %, red at 10 % and below.
- Gray number: a "last known" value, for example while the mouse sleeps.
  Gray `--`: no value (no dock found, or nothing read yet).
- When no reading ends for two minutes longer than the chosen interval
  (a device can block the program), the number turns gray and the menu
  says "no answer". Plug the dock in again or restart the program; the
  number comes back by itself once a reading ends.
- Runs once for each user: a second start only shows a notification
  and closes, so two copies never ask the dock at the same time. It
  does not notice the other AJAZZ Battery Tray app; quit that yourself.
- Reads the battery every 30 seconds in the background. The window offers
  15, 30, 60 and 120 seconds.
- Shows a Windows notification when a fresh value falls below 50, 25
  or 10 % and when a receiver that worked is unplugged. Each of the
  three levels can be turned off in the window ("Notify below 50%" and
  so on). A level turned on while the battery is already below it
  notifies once at the next reading, unless that level was already
  passed together with a more urgent notification (then it waits until
  the mouse is charged again). The sender is "AJAZZ
  Battery Tray" after an installation with the setup program, and
  "Windows PowerShell" for a copy that was only unpacked. Notifications follow the Windows settings (Focus
  assist can hide them).
- Texts in English, Russian and Ukrainian. The language follows Windows;
  the choice "Language" in the window overrides it. Device names and error details stay
  in English.
- "Start with Windows" in the window adds or removes a start-up entry for
  the current user (registry value `AJAZZBatteryTrayRust` under
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`). It points at
  the place the program was started from, so tick it again after moving
  the file. No administrator rights are needed.
- Sets the clock on the dock screen to this computer's local time:
  "Sync dock time now" does it once, "Auto-sync dock clock (5 min)"
  does it for every dock when it is turned on, for a dock that is
  plugged in later, and then for each dock every five minutes. The
  automatic update is off by default, because it is the only thing
  here that changes the dock. After "Sync dock time now" a line at the
  top of the menu (and a notification) says how many docks
  took the time and how many did not. The dock itself gives no
  confirmation, so look at its screen. Close the official AJAZZ
  program first. If the settings cannot be saved after the automatic
  update was turned off, a warning says that it comes back after a
  restart.
- Shows the mouse charge on the dock screen ("Charge on the dock
  screen" in the window): "At 25% and below" puts the number (red below
  10 %, yellow otherwise) in place of the dock's clock while the charge
  is low and brings the clock back after charging; "Always" keeps the
  number there all the time (white above 25 %). "Always, with date, CPU
  and RAM" shows a panel instead: the charge in large digits with a
  bar, the date, the mouse model once the mouse has told it, and how busy the processor and the memory are. The
  panel is sent when the charge changes and otherwise at most every ten
  minutes, while the mouse is awake. Sending it takes the dock about
  eight seconds, and the dock cannot replace only a part of a picture,
  so the panel shows no running time. Off by default. Only a
  value just read from an awake mouse is shown. A new number is sent
  only when it changes, because the dock shows a short progress bar
  each time; going back to the clock takes the dock about nine
  seconds. Changing between the two ways of showing brings the clock
  back first; the new number follows after the next reading. "Exit" tries to bring the clock
  back before the program closes. This is a best effort, not a
  promise: the program waits for at most 15 seconds in all (a reading
  that is still running and several docks share that time), and a
  dock may not confirm. If a dock may still show the number, a
  notification says so; start the program again and choose "Off", or
  unplug the dock and plug it in again. A program that is ended in
  another way leaves the last number on the dock. If
  the settings cannot be saved after "Off" was chosen, a warning says
  that the charge is shown again after a restart.
- "Icon color" in the window offers six colors for the icon while the
  battery is fine: green, blue, purple, teal, pink and slate. Orange
  (25 % and below), red (10 % and below) and gray (old or no value)
  stay as they are, so a warning always looks the same.
- "Local API for other programs (this computer only)" in the window
  lets another program on this computer read the battery values, for
  example the Home Assistant bridge in `integrations/home-assistant`.
  It is off at every start and stays on only until it is turned off
  or the program closes. While it is on, the program answers one kind
  of request, `GET http://127.0.0.1:18789/v1/batteries`, and only
  when the request carries the secret token. The address and a new
  token are written to `local-api.txt` next to the settings file
  (readable by you only on macOS and Linux) and opened in the text
  editor; the file is removed when the API is turned off. Other
  computers cannot reach the address, and web pages are refused. The
  answer has the same format as the one of the Windows app: per
  device a kind, a number that is valid until the program closes, a
  status, the value and when it was measured. It never holds device
  names, paths or serial numbers. Nothing is sent to a device for it.
- "Save a copy of the settings" in the window copies the settings file
  and the file with the device names into the folder `settings-copy`
  next to them and shows that folder. "Restore the settings from the
  copy" brings both back and uses them at once. There is one copy; a
  new one takes the place of the whole old one. The two files always
  go together: a file that does not exist when the copy is saved is
  not in the copy, and restoring that copy removes it again.
  Everything is read before anything is changed; if a step fails, the
  files already changed are put back and a notification says that
  nothing was changed. Only when putting them back fails too, the
  notification asks you to check the settings, and the program reads
  the files again. Take the folder along to move your choices to
  another computer.
- Shows which mouse is behind a dock: `AJAZZ AJ159 APEX (2.4 GHz dock
  3151:5007 #1)`. Both docks have the same USB ID, so the program asks
  the mouse itself right after its first fresh battery value (a
  sleeping mouse cannot answer), and again after the mouse slept, was
  off or the dock was unplugged. A mouse that does not answer is asked
  less and less often. A model it does not know is shown with its number. If the
  mouse gives no answer, the line looks as before. Your own name for
  the device, see below, is shown instead of the model. If you pair
  another mouse with the same dock, the new model shows after the next
  time the mouse slept or the dock was unplugged. Tried with a white AJ159.
- Lets you give devices your own names: type one under "Each device" on
  the page "Battery" of the window and press Enter; an empty field
  brings the usual name back. The same place has the device's own
  notifications, its reading interval, its icon color and whether the
  icon shows it. "Edit names, levels and intervals as a text file" opens
  `device-names.txt` (next to the settings file) in the text editor, with one line per device seen so far.
  Write a name after `=`, for example
  `2.4 GHz dock 3151:5007 #1=Desk mouse`, and save. From the next
  reading the menu and the notifications say
  `Desk mouse (2.4 GHz dock 3151:5007 #1)`. A name can have up to 40
  characters; nothing after `=` shows the device as usual. A line
  can also give one device its own notification levels: add
  `| alerts=25,10` after the name (a list out of 50, 25 and 10;
  `alerts=` alone keeps that device silent). They take the place of
  the levels chosen in the window for that device only. A list with
  anything else in it, such as `alerts=100` or `alerts=25,soon`, is
  not used at all: that device keeps the levels from the window. In the
  same way `| interval=300` gives one device its own reading interval
  in seconds (15 to 3600): it is then read at most that often, while
  the others follow the window. Between its readings the device keeps
  its value in the menu, nothing is written to its history, and the
  local API reports the value as last known. `| icon=off`, or the
  switch "Show on the tray icon" under "Each device", leaves a device
  out of the number on the icon and its tooltip; it is still read,
  listed and watched for a low battery. `| color=teal` (green, blue,
  purple, teal, pink or slate) gives a device its own icon color while
  the battery is fine; one icon for all devices has the color of the
  device whose charge it shows. With `| unplug=off` unplugging this
  device raises no notification. A name itself cannot
  contain the sign `|`. A name
  belongs to a place in the list (`#1`, `#2`), not to one piece of
  hardware: with two receivers of the same kind the names, and the
  notification levels and intervals given with them, can swap
  after a restart or after plugging them in again. The names
  stay on this computer and change nothing else: history files keep
  the usual device name.
- "Notify when a receiver is unplugged" and "Keep battery history" in
  the window turn these two off; both are on at first. With the history
  off nothing is written, earlier lines stay in the files, and the
  menu does not say how many hours are left.
- Keeps a battery history on this computer only: one small text file
  per device in the folder `history` next to the settings file
  ("Open battery history folder" in the window shows it). The format is
  the one of the Windows app (`utc_timestamp,percent,state`); a line
  is added when the value changes or five minutes pass, and lines
  older than 30 days are removed. Delete the folder to start over.
  After at least 30 minutes of measurements in a row that lost 3
  percent or more, the menu also says about how many hours are left
  at that rate. This is what was seen lately, not a statement about
  the health of the battery.
- "Show battery chart" in the window draws this history: one page with
  the last 24 hours, 7 days and 30 days of every device seen since the
  program started, opened in your browser. Hold the pointer over the
  line to see the time and the charge. The line has a gap where
  nothing was measured. The page is the file `battery-chart.html` next
  to the settings file; it is made anew at each click, holds no
  scripts and loads nothing from the internet.
- "Save diagnostic report" in the window writes a report for support and
  opens it in Notepad (macOS: the default text editor). It lists every
  AJAZZ interface with its USB revision, the battery replies of
  supported docks, of the AULA L99 keyboard when reading it is turned on,
  and the connected models that are not supported yet.
  It is the same report as `ajazz diagnose`; nothing is sent to a model
  that is not supported. The file is `diagnostic-report.txt` next to
  the settings file, and its path is shown as a menu line.
- Remembers the keyboard switch, the dock clock switch, the dock screen
  choice, the interval,
  the notification levels and the language in
  `%APPDATA%\ajazz-tray\settings.txt` (plain text; delete it to go
  back to the defaults). The file is replaced in one step, so it is
  never left half written. If it cannot be saved, a notification says
  so, and warns when the keyboard switch would come back on after a
  restart.
- Hover over the icon to see one line per device.
- Windows: double-click the icon to read the battery now, as in the
  C# app. Not tried on a real desktop yet.
- Right-click for the menu (macOS: left-click works too). It is short:
  the device lines, "Open the window", "Refresh now", "Sync dock time
  now", "Charge on the dock screen" and "Exit".
- "Open the window" shows the devices with their charge and every
  setting, on four pages: Battery, Dock, Notifications and Program. A
  change works at once. Closing the window does not stop the program.
  The window is a second process of the same file and never talks to
  a device itself. It needs OpenGL 2.0 or newer. Where it cannot be
  shown (for example in some virtual machines), a notification says so
  and the menu then holds every setting. Tried in a Linux test session
  so far, not on a real desktop.
- AULA L99 keyboard (2.4 GHz dongle `05AC:024F`): tick "Also read AULA
  L99 keyboard" in the window. It is off until you tick it, because other
  AULA keyboards use the same USB IDs and were not tested. With several
  devices the icon shows the lowest fresh value; the tooltip and the
  menu list all of them. The dongle can answer while the keyboard is
  switched off, and nothing in the answer tells this, so the number can be
  the last one the dongle heard. The answer does not say either whether
  the keyboard is being charged.
- "Separate icon for each device" in the window (page "Program") gives
  every plugged-in device an icon of its own instead. All icons have the
  same menu. Off by default.

- "Check for a new version" in the window asks GitHub for the list of
  versions of this Rust program when you click it. It says what
  it found and opens the page of a newer version in the browser;
  nothing is downloaded or installed by itself. The request is made by
  the system tool `curl` (part of macOS and of Windows 10 and newer; on
  Linux the package `curl`) and holds nothing about you or your
  devices. No Rust version is published yet, so for now the answer is
  "No newer version was found".
- "Check for a new version every day" (off until you tick it) does the
  same by itself: a minute after the start and then once a day while
  the program runs (an hour later after a failure). It only shows a
  notification, once per new version, and opens no page. Each look
  loads about 2 megabytes.
- "Also show AJAZZ Bluetooth devices" (Windows and Linux, off until
  you tick it) adds one line per paired Bluetooth device whose name
  contains AJAZZ, AJ159 or AJ179. The program sends nothing to the
  device: it shows the charge the system already keeps (on Windows
  the value from the list of paired devices). The number is shown as
  "last known", because this program did not measure it. A device
  that is not connected, or for which the system keeps no charge,
  has a line without a number. Two devices with the same name each
  get a line (the second one ends with `#2`). These lines count for the icon and
  the menu only; they raise no notifications and are not in the
  history or the local API. Not tried with a real Bluetooth device
  yet. macOS has no such switch yet.

It sends the battery status requests and the question about the mouse
model, the same ones the Windows app sends, and changes no setting of the mouse. The only file it writes
is its own settings file; the only registry value it touches is its own
start-up entry, and only when you use that menu line. It shows no
serial numbers. It uses the internet only when you pick "Check for a
new version" or turned the daily check on.

## Setup program for Windows

`ajazz-rust-setup-windows-x64.exe` (an artifact of the same name in the
"Test experimental Rust core" workflow on GitHub) installs the program
into `C:\Program Files\AJAZZ Battery Tray`, the folder of the regular app,
and adds it to the Start menu. Windows asks for administrator rights.

**It replaces the regular AJAZZ Battery Tray.** When that app is installed,
setup says so before it begins, closes it if it runs, and removes it after the new files are in place. If the regular app started
with Windows, this program does so from then on. If the
regular app cannot be removed, setup says so, ends with exit code 20 and
leaves that app as it was; start setup again to retry. If only the start
with Windows could not be taken over, setup says so and ends with code 21.
Turn it on in the window of the program then; starting setup again does not
help, because the regular app is already gone. If you gave the
password of another Windows account, setup changes nothing and asks you to
remove the regular app yourself first. The settings and history
of the regular app stay in their folder; see "Choices of the regular app"
for what this program takes over. To go back, remove this program and install the regular app
again. A portable copy of the regular app is left alone; do not run both
at the same time.

The setup program is not signed, so Windows may warn before it starts.

Test copies made before 25 December 2026 were installed for one user, in
another folder. Remove such a copy first, or Windows lists the program
twice.

A newer version is installed over the old one. A running program is
closed first: setup asks it to close, so the dock gets its clock back, and
ends it when it did not do so after 20 seconds. The versions before
31 December 2026 do not know this request and are always ended; when such a
version shows the charge on the dock screen, choose "Exit" in its menu
yourself first. The program cannot start while setup is working. Only the
installed copy of this user is ended. A copy started from another folder is
asked too, but never ended by force, and one of another user is left alone;
setup then says that the program still runs and changes nothing. The same
happens when you give the password of another Windows account while the
program runs: setup closes nothing then, neither for you nor for them. The
program is removed in the Windows settings under "Apps"; its start-up
entry goes with it, your settings, names and history stay.

Status: installed and removed on a build machine only, not on a real
computer yet.

## Choices of the regular app

On its very first start, when it has no settings file yet, the program
uses what you chose in the regular AJAZZ Battery Tray (Windows, macOS or
the High Sierra edition): the reading interval, the language, the
notification levels, the notification about an unplugged receiver, the
battery history switch, the automatic dock clock, the AULA L99 keyboard,
separate icons and the daily look for a new version. A choice the regular
app has not stored keeps the default of this program. The files of the
regular app are only read. When both macOS apps were used, the one for
macOS 13 and newer counts. If the choices cannot be saved, a notification
says so; they are used until you exit, and the next start tries again.

When a device is seen for the first time, its battery history of the last
30 days is added to the one of this program. On Windows its name, icon
color, notification levels, reading interval and "not in the tray" come
along too. This happens once per device: it then has a line in
`device-names.txt`, and a device with a line is left alone. A mouse on a
cable is new here, because the regular app reads docks only.

This happens before the first battery reading, so a device you silenced
there stays silent here. If the battery notifications were turned off there
altogether, they are off here too, and the levels of single devices are not
taken over. With "Keep battery history" off, no history is taken over. If
something cannot be read or saved, the menu says so, your choices are used
all the same, and the program tries again at the next reading.

To take everything over again, choose "Exit", delete `settings.txt` and
`device-names.txt` of this program and start it.

## macOS (Intel, 10.13 High Sierra or newer)

The same program builds for macOS and shows the number in the menu bar.
Status: the build machine starts the app and its window on macOS 15 and
checks that the program needs no system function newer than macOS 10.13.
Nobody has started it on High Sierra or with a real dock yet.

How to try it:

1. Download `ajazz-rust-app-macos-intel-10.13` from the latest run of the
   "Test experimental Rust core" workflow and unpack it until you see
   `AJAZZ Battery Tray Rust.app`.
2. Move the app to the "Applications" folder. This matters: macOS runs a
   downloaded app that was not moved from a temporary copy, and then
   "Start at sign-in" cannot be turned on.
3. Quit the regular AJAZZ Battery Tray app. Both can stay installed, but
   do not run them at the same time.
4. Hold the Control key, click the app, choose "Open" and confirm. This is
   needed once, because the app is not signed with an Apple certificate.
   On macOS 15 and newer, start it, then choose "Open Anyway" in System
   Settings, "Privacy & Security".

If nothing appears in the menu bar, start it in Terminal and send the text
it shows:

```sh
"/Applications/AJAZZ Battery Tray Rust.app/Contents/MacOS/ajazz-tray"
```

Differences from Windows:

- notifications are shown through the system's `osascript` tool, so
  macOS lists them under "Script Editor"; allow notifications for it
  in System Settings if nothing appears;
- "Start at sign-in" in the window writes or removes the start-up file
  `~/Library/LaunchAgents/io.github.isentinel.ajazz-tray-rust.plist`.
  It takes effect at the next sign-in and points at the place the
  program was started from, so tick it again after moving the app;
- settings are kept in
  `~/Library/Application Support/ajazz-tray/settings.txt`;
- no Dock icon; close it with "Exit" in its menu.

To build the app on a Mac, see `bash rust/macos/build-app.sh --help`.

## Linux

The same program builds for Linux and shows the number in the tray of
the desktop. Status: tried on Debian with KDE and a white AJ159 on
2026-12-24; other desktops were not tried. The Python app in `linux/` stays
the Linux app; this is a trial next to it.

What it needs:

- A desktop with a tray for "AppIndicator" icons: KDE Plasma, Xfce,
  Cinnamon, MATE, and GNOME with the "AppIndicator and
  KStatusNotifierItem Support" extension.
- The libraries GTK 3 and Ayatana AppIndicator. On Debian and Ubuntu:
  `sudo apt install libgtk-3-0 libayatana-appindicator3-1`.
- For the window: OpenGL (Mesa) and, on X11, the package
  `libxkbcommon-x11-0`. Without them the menu holds every setting.
- The right to read the dock without `sudo`: install the udev rule
  from `linux/udev/70-ajazz-dock.rules` as described in
  `linux/README.md`, then plug the dock in again.

Differences from Windows:

- The tray shows no text when the pointer rests on the icon; open the
  menu to read the lines.
- "Show battery chart" may fail to open in a browser installed as a
  Snap or Flatpak package, because such browsers cannot read hidden
  folders. Copy `battery-chart.html` out of the settings folder then.
- Notifications go through the desktop's `/usr/bin/notify-send` tool
  (package `libnotify-bin`). Without it the icon still changes.
- "Start at sign-in" writes or removes the file
  `~/.config/autostart/ajazz-tray-rust.desktop` for the current user.
  It points at the place the program was started from. The file is
  put in place in one step and a link at that place is never
  followed; if the change fails, a notification says so and nothing
  is changed.
- "Also show AJAZZ Bluetooth devices" reads the charge through the
  system tool `/usr/bin/busctl` and BlueZ. Devices that are not
  paired are left out. One look at Bluetooth takes at most about
  five seconds and 32 devices; what does not fit is left out that
  time.
- The settings file is `~/.config/ajazz-tray/settings.txt` (or under
  `$XDG_CONFIG_HOME`). Files and folders open through
  `/usr/bin/xdg-open`.

Download `ajazz-cli-linux-x64-experimental` from the latest run of
the "Test experimental Rust core" workflow on GitHub, unpack it, quit
the Python tray app, and start the program from a terminal:
`chmod +x ajazz-tray && ./ajazz-tray`.

## How to try it on Windows

1. Download `ajazz-cli-windows-x64-experimental` from the latest run of
   the "Test experimental Rust core" workflow on GitHub (Actions tab,
   section "Artifacts") and unpack it.
2. Quit the AJAZZ Battery Tray app and the vendor software first: only
   one program at a time should talk to the dock.
3. Double-click `ajazz-tray.exe`. No window opens; look for a new square
   icon in the tray (it may be hidden behind the `^` arrow).
4. To close it, use "Exit" in its menu.

Windows may warn about an unknown publisher because test builds are not
signed.

If the icon shows `--` although the mouse works, run
`ajazz.exe battery --verbose` from the same folder and send the output.

## Program icon

`ajazz-tray.exe` carries its own icon (a white battery on green), shown
in Explorer and the task manager. It is stored in
`assets/ajazz-tray.ico` and drawn by `assets/make_icon.py`
(`python make_icon.py --help`). The number in the tray is a different
picture, drawn by the program while it runs.

The build stops if the icon cannot be added. After the build,
`rust/tools/check_windows_icon.py` reads the resources inside the file
and confirms the icon group, every picture it names and the description
(`python check_windows_icon.py --help`).

## Build it yourself

From the `rust/` folder on Windows (Rust from <https://rustup.rs>):

```sh
cargo build -p ajazz-tray --release
# result: target/release/ajazz-tray.exe
```

On Linux install the build packages first:
`sudo apt install libudev-dev libgtk-3-dev libayatana-appindicator3-dev`.
The display rules are tested everywhere with `cargo test -p ajazz-tray`.
