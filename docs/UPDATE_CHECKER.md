# Automatic updates from GitHub releases

## How it works (Windows, macOS and Linux)
1. About one minute after start, and then once a day, the tray asks GitHub
   for the list of releases of `iSentinel/AJAZZ-Battery-Tray`.
2. If a newer version exists, the tray downloads the release file and its
   `.sha256` checksum file from the same release, using a fixed address
   (`https://github.com/iSentinel/AJAZZ-Battery-Tray/releases/download/<tag>/<file>`).
3. The SHA-256 sum of the downloaded file must match the checksum file.
   Otherwise the file is deleted and nothing is installed.
4. The tray asks: "Version X is downloaded and verified. Restart now?".
   Only after **Yes** is the new version installed and started.

A checksum protects against a damaged download. It is not a publisher
signature: it proves the file matches the release, not who built it.

Right before installing, each system checks the file again in a place
nobody else can change it at that moment, so a file swapped after the
first check is refused:
- Windows opens the file so other programs cannot change it, checks the
  SHA-256 again and uses only that open copy.
- Linux runs the install step as root: it copies the package into a new
  root-only folder, checks SHA-256, package name and version there, and
  only then calls `apt-get`.
- macOS checks the unpacked app's bundle ID, `AJAZZReleaseTag` and code
  seal (`codesign --verify --deep --strict`) before offering it.

## Windows details
- Installed copy (the folder contains `unins000.exe`): the tray runs
  `AJAZZBatteryTray-Setup-win-x64.exe /VERYSILENT ... /relaunch=1`.
  Windows asks for administrator permission, the setup closes the tray,
  installs the new version and starts it again.
- Portable copy: the running EXE is renamed to `AJAZZBatteryTray.exe.old`
  (the backup), the checked new file is written in its place and started
  with `--after-update <old process id>`. If writing or starting fails, the
  old EXE is put back. The new copy waits for the old one to close and
  deletes the backup only after its tray has started. If the new version
  ever fails to start, rename `AJAZZBatteryTray.exe.old` back by hand.
  The folder must be writable.
- Downloads go to a new folder with a random name under
  `%LOCALAPPDATA%\AJAZZBatteryTray\updates`, deleted when the update is
  declined or fails. Only HTTPS
  addresses on `github.com`, `objects.githubusercontent.com` and
  `release-assets.githubusercontent.com` are accepted.
- **Settings > Update preferences** turns daily checks on or off and selects
  the stable or experimental (beta) channel. Checks are on by default; a beta
  build follows beta releases by default. A saved choice is kept, so users
  who turned checks off earlier must turn them on again.
- **Check for updates...** looks up a release on request; **Download and
  install** then runs steps 2-4 above.
- Automatic checks pause while global notifications are turned off.

## macOS details
- The release tag of the build is stored in `Info.plist` under
  `AJAZZReleaseTag`; the release workflow checks that it matches the tag.
- The tray downloads `AJAZZBatteryTray-macOS-universal.zip`, checks it against
  `AJAZZBatteryTray-macOS-universal.sha256` and unpacks it with `ditto`.
- After **Restart now** `update-helper.sh` (copied out of the bundle
  first) waits for the tray to quit, moves the old app into a new backup
  folder with a random name, moves the new app in and opens it. If the
  move or the start fails, the old app is put back and opened. The backup
  is deleted only after the new app was opened.
- Size limits: 4 MiB release list, 1 KiB checksum file, 100 MiB ZIP. The
  temporary download folder is deleted on decline or failure.
- The app folder must be writable. If the app runs straight from Downloads
  (macOS then starts it from a temporary read-only copy), the tray opens the
  release page instead. Move the app to `/Applications` first.
- A beta build follows beta releases; a stable build only stable releases.
- **Check for updates...** in the menu bar checks on request.
  **Settings > Automatically check for updates** turns daily checks off.
- The app is not notarized by Apple, so macOS may warn the first time a
  manually downloaded version is opened.

## Linux details
- Only the tray (`ajazz-linux tray`) checks for updates. The menu has
  **Check for updates** and **Automatically check for updates** (on by
  default, saved as `automatic_updates` in `~/.config/ajazz-linux/settings.json`).
- Installed from the `.deb` package: the tray downloads the new
  `ajazz-linux_<version>_all.deb` (exactly the name for that tag), checks it
  against `ajazz-linux-SHA256SUMS` from the same release and, after **Yes**,
  runs the root step described above through `pkexec` (the desktop asks
  for the password). Then the tray starts again with the new version.
- Other installs (pip, Arch PKGBUILD, Flatpak): the tray only shows a notice
  and opens the release page, because their own package tools update them.
- Downloads go to a new private folder under `~/.cache/ajazz-linux/updates`
  and are deleted after the install, on decline or on failure.

## Tests of the failure paths
- Windows (shared test project): launch failure, missing process and a
  file changed after the check all restore the old EXE; a successful swap
  keeps the backup until the start is confirmed; setup runs silently with
  `/relaunch=1`.
- Linux (`tests/test_updater.py`): the root step runs with stand-in
  `apt-get`/`dpkg-deb`; a changed file or another package name is refused.
- macOS (`macos/test-update-helper.sh`, run by the macOS build): replace,
  rollback after a failed start or move, and backup cleanup.
- Not yet covered: a real Inno Setup install with `/relaunch=1`, and real
  installs on physical machines.

## Not covered
- The High Sierra edition is a separate app with its own releases and does
  not update itself.
- Only versions that contain this updater can update themselves. Version
  v0.4.0-beta.1 and older must be updated by hand once.

## Earlier safety rules that still apply
- Version tags are compared strictly by major/minor/patch and beta number;
  stable beats beta of the same base. Unknown tag formats are ignored.
- Release lookup: fixed GitHub API address, no login or cookies,
  15-second limit, 2 MiB response limit, first 100 releases (Windows).
- **Verify downloaded release...** still checks a manually downloaded
  Windows file against its `.sha256` file without running it.
