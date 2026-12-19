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

A checksum protects against a damaged download. On its own it is not a
publisher signature: it proves the file matches the release, not who
built it. On macOS and Linux the checksum file is therefore also signed
with the project's release key (see below). On Windows the checksum is
the only check for now, because the EXE has no publisher certificate.

Right before installing, each system checks the file again in a place
nobody else can change it at that moment, so a file swapped after the
first check is refused:
- Windows opens the file so other programs cannot change it, checks the
  SHA-256 again and uses only that open copy.
- Linux runs only the fixed helper `/usr/libexec/ajazz-linux/install-update`
  as root (installed and owned by the package, allowed by its own polkit
  rule). It copies the files into a new root-only folder, checks the
  **release signature** against the public key in
  `/usr/share/ajazz-linux/release-signers`, then SHA-256, package name,
  version for the tag and that the version is newer, and only then calls
  `apt-get`.
- macOS first checks the publisher signature of the checksum file, then
  the SHA-256 of the ZIP, then the unpacked app's bundle ID,
  `AJAZZReleaseTag` and code seal (`codesign --verify --deep --strict`)
  before offering it.

## Windows details
- Installed copy (the folder contains `unins000.exe`): the tray runs
  `AJAZZBatteryTray-Setup-win-x64.exe /VERYSILENT ... /relaunch=1`.
  Windows asks for administrator permission, the setup closes the tray,
  installs the new version and starts it again.
- Portable copy: a running EXE cannot be overwritten, so the file is
  replaced by a separate helper after the tray has closed. The EXE is
  never missing at any moment:
  1. The tray writes the checked new file in full next to the EXE as
     `AJAZZBatteryTray.exe.new`, flushes it to disk and checks it again.
  2. The tray copies itself to the temporary folder as
     `AJAZZBatteryTray-update-helper-<id>.exe`, starts that copy with
     `--finish-update <EXE> <process id> <SHA-256 of the new file>` and quits.
  3. The helper waits for the tray to close, copies the old EXE to
     `AJAZZBatteryTray.exe.old` (complete on disk before the next step),
     writes the empty marker `AJAZZBatteryTray.exe.pending`, then opens the
     `.new` file so that nobody else can change, move or delete it, checks
     its SHA-256 against the sum from step 2 and moves exactly this open file
     in place of the EXE in one step. A changed file is refused. Then it
     starts the new version with `--after-update`; a file Windows cannot
     start counts as a failed start.
  4. The new version confirms its start after 10 seconds by deleting the
     marker, then the backup. If it ends before that (crash, killed), the
     helper keeps it as `.failed`, puts the backup back in one step and
     starts the old version.
  If the replacement fails, the old EXE is unchanged; the helper removes
  the backup, marker and `.new` file and starts the old version again. An
  existing backup is never deleted by an update; the update is refused.
- Repair at the next normal start, for example after a power loss that
  stopped the helper:
  - marker and backup found (the new version never confirmed): the tray
    starts the helper with `--finish-rollback`, which waits for the tray to
    close, keeps the new file as `.failed` and puts the backup back in one
    step;
  - a `.new` file or a marker without a backup (stopped before the
    replacement, the EXE is still the old one): these leftovers and old
    helper copies are deleted.
- A normal start also waits these 10 seconds before deleting a backup.
- A working helper holds a lock (a named mutex for the Windows session).
  The locks are always taken in the same order, so no two programs wait
  for each other:
  - the tray quits only after the helper holds the helper lock: the
    helper writes a `.ready` file next to its copy, and the tray waits up
    to 15 seconds for it (otherwise it stops the helper and keeps running).
    So a normal start made just after the tray has closed cannot clean up
    the files of the running update; the same applies to the rollback
    helper, which is started before the "only one tray" mutex is released;
  - a normal start first waits for the helper lock and only then takes
    the "only one tray" mutex. It repairs the files while it holds the
    helper lock and releases that lock before the tray runs;
  - the new version started by a helper takes only the "only one tray"
    mutex, so it never waits for the helper that watches it. A normal
    start made at the same moment waits, then sees that a tray already
    runs and closes;
  - if the helper lock stays busy for longer than the helper can work
    (90 seconds), the tray starts but leaves every update file as it
    is; the next start repairs them.
- A helper changes nothing when it cannot get the lock in time, or when
  the program it waits for does not close within 30 seconds. An update
  helper then leaves the old EXE and the `.new` file in place; a rollback
  helper leaves the files for the next start.
- The helper commands are part of the release build, because they must
  run there. They only ever swap the EXE with its own `.new`, `.old` and
  `.failed` files, and `--finish-update` uses the new file only if it
  matches the SHA-256 it was given. A program that can start the helper
  with its own sum can also write to the portable folder directly, so this
  does not open a new way in.
- A setup that does not start (for example, the Windows permission prompt
  was declined) is reported as an error; the tray keeps running.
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
- The tray downloads `AJAZZBatteryTray-macOS-universal.sha256` and its
  signature `AJAZZBatteryTray-macOS-universal.sha256.sig`, and checks the
  signature with `/usr/bin/ssh-keygen -Y verify` against the public key in
  the app (`Contents/Resources/release-signers`). Only then it downloads
  `AJAZZBatteryTray-macOS-universal.zip`, checks it against the checksum
  file and unpacks it with `ditto`. A release without a valid signature
  is never installed automatically.
- After **Restart now** `update-helper.sh` (copied out of the bundle
  first) waits for the tray to quit, moves the old app into a new backup
  folder with a random name, moves the new app in and opens it. The new
  app must still be running 5 seconds later. If the move, the start or
  this check fails, the old app is put back and opened. The backup is
  deleted only after the check passed.
- Size limits: 4 MiB release list, 1 KiB checksum file, 4 KiB signature,
  100 MiB ZIP. A download is stopped as soon as it passes its limit. The
  temporary download folder is deleted on decline or failure.
- The app folder must be writable. If the app runs straight from Downloads
  (macOS then starts it from a temporary read-only copy), the tray opens the
  release page instead. Move the app to `/Applications` first.
- A beta build follows beta releases; a stable build only stable releases.
- **Check for updates...** in the menu bar checks on request.
  **Settings > Automatically check for updates** turns daily checks off;
  an automatic check that is already running is stopped at once, even in
  the middle of a download, no further file is requested, and what was
  downloaded is deleted.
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
- The root helper pins each input inode without opening special files,
  rejects symlinks/non-regular files and oversized input, then copies
  bounded bytes from that pinned inode into private staging. Signature,
  checksum and package metadata are checked on the staged copy.
- A fixed root-owned lock in `/run` serializes signature verification,
  installed-version validation and installation across helper invocations.
  If unavailable after 30 seconds, the helper refuses with exit code 6.
  This lock does not serialize unrelated package managers; apt retains
  its own package database locking and default no-downgrade behavior.
- Other installs (pip, Arch PKGBUILD, Flatpak): the tray only shows a notice
  and opens the release page, because their own package tools update them.
- Downloads go to a new private folder under `~/.cache/ajazz-linux/updates`
  and are deleted after the install, on decline or on failure.

## Release signing key (macOS and Linux)

The release workflow signs `AJAZZBatteryTray-macOS-universal.sha256` and
`ajazz-linux-SHA256SUMS` with the secret `RELEASE_SIGNING_KEY`
(`ssh-keygen -Y sign`, namespace `ajazz-release`) and publishes the
`.sig` files. It fails without the secret and checks the signatures
against `macos/release-signers` and `linux/packaging/release-signers`.
Current key fingerprint: `SHA256:t6BT7j+c4JJoN8GwD+mp1q6k/29PwG1vUpEIaqWnhh0`.

To change the key: create a new one with
`ssh-keygen -t ed25519 -C ajazz-release -N "" -f ajazz-release`, store the
private file with `gh secret set RELEASE_SIGNING_KEY < ajazz-release`, and
replace the key line in `macos/release-signers` and
`linux/packaging/release-signers` with
`ajazz-release namespaces="ajazz-release" <contents of ajazz-release.pub>`.
Installed versions trust only the key they shipped with, so after a key
change the next version must be installed by hand once.

## Test commands are not in release builds

The Windows test command `--self-test-portable-update` and the test
switch `AJAZZ_TEST_FAIL_AFTER_UPDATE` exist only in CI test builds
(`dotnet publish -p:UpdateSelfTest=true`). `tools/Assert-NoTestHooks.ps1`
checks the EXE in the CI build and in the release workflow before
publishing; a release EXE that contains them stops the release.

## Tests of the failure paths
- Windows (shared test project): the tray only stages the file and
  starts the helper; a changed file, a helper that does not start and an
  existing backup are refused; the helper refuses a staged file changed
  after the check and restores the old version when the new file cannot
  be started; the helper replaces the EXE and keeps the
  backup until the start is confirmed, restores the old version after a
  failed start and keeps the old EXE when the replacement fails; each
  interrupted state is repaired at the next start; helpers change nothing
  when the program does not close or another helper holds the lock; the
  a helper that ends before it is ready is refused; a normal start made
  after the tray closed but before the helper goes on cannot get the lock
  and the helper then finishes the update; the
  startup lock order lets the new version run while a normal start waits,
  and a start that waits too long goes on without touching update files;
  setup runs silently with `/relaunch=1`.
- Linux (`tests/test_install_update.py`): unprivileged fixtures use real
  signatures and package metadata with stand-in installation. They reject
  special files, oversized input and failed lock acquisition, and force
  overlapping requests to verify that only one can install the same
  version. Native privileged package installation remains a separate gate.
- macOS (`macos/test-update-helper.sh`, run by the macOS build): replace,
  rollback after a failed start or move, and backup cleanup. The app's
  `--self-test` also checks that a signed checksum file is accepted and a
  changed one or one signed with another key is refused, and that
  cancelling stops a download from a local server that never answers.
- End-to-end in CI, from an older build to the current one:
  - Windows (`tools/Test-WindowsUpdate.ps1`): portable upgrade through
    the helper with a confirmed start and deleted backup; rollback when the
    new copy fails before confirming; rollback by the helper when the new
    copy is killed; rollback at the next start when the helper and the new
    copy are both killed (power loss); rollback when the new file is not a
    program Windows can start; a start after a copy interrupted by
    power loss keeps the old version and removes the leftovers; setup
    upgrade from an older installer with `/relaunch=1`, new version still
    running after 20 s; a setup blocked by the running tray fails and
    leaves the installed version working; uninstall exit code.
  - macOS (`macos/test-update-e2e.sh`): real apps in a test Applications
    folder; upgrade keeps the new version running; a new version that quits
    at once is rolled back and the old one runs again.
  - Linux (`linux/packaging/test-upgrade.sh`): real packages and a test key;
    changed package and foreign signature refused, upgrade works, downgrade
    refused, a failing package install keeps the working version.
- Not covered: the download from GitHub inside these tests, the password
  dialogs (UAC, polkit), and installs on physical machines.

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
