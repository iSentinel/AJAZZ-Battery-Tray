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

## Windows details
- Installed copy (the folder contains `unins000.exe`): the tray runs
  `AJAZZBatteryTray-Setup-win-x64.exe /VERYSILENT ... /relaunch=1`.
  Windows asks for administrator permission, the setup closes the tray,
  installs the new version and starts it again.
- Portable copy: the running EXE is renamed to `AJAZZBatteryTray.exe.old`,
  the new `AJAZZBatteryTray-win-x64.exe` takes its name and is started with
  `--after-update <old process id>`. The new copy waits for the old one to
  close and removes the `.old` file. The folder must be writable.
- Downloads go to `%TEMP%\AJAZZBatteryTray-update\<tag>`. Only HTTPS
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
- After **Restart now** a small shell script waits for the tray to quit,
  replaces `AJAZZ Battery Tray.app` (the old copy is restored if the move
  fails) and opens the new version.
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
  `ajazz-linux_<version>_all.deb`, checks it against `ajazz-linux-SHA256SUMS`
  from the same release and, after **Yes**, runs
  `pkexec apt-get install -y <file>` (the desktop asks for the password).
  Then the tray starts again with the new version.
- Other installs (pip, Arch PKGBUILD, Flatpak): the tray only shows a notice
  and opens the release page, because their own package tools update them.
- Downloads are kept in `~/.cache/ajazz-linux/updates`.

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
