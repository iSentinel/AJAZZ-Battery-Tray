#!/bin/bash
# End-to-end test of the macOS update swap with real apps (CI on macOS).
#
# Usage: bash macos/test-update-e2e.sh "dist/mac/AJAZZ Battery Tray.app"
#
# 1. Upgrade: an "old" copy (release tag v0.0.1-beta.1) runs from a test
#    Applications folder; update-helper.sh replaces it with the built app
#    while the old one quits. The new version must keep running, carry the
#    new tag, and no backup may be left.
# 2. Rollback: the new copy quits right after start (its program is
#    replaced by a script that exits). The helper must put the old app
#    back and start it again.
# Nothing is downloaded or published; all test apps are removed at the end.
set -euo pipefail
if [[ $# -ne 1 || "$1" == "-h" || "$1" == "--help" ]]; then
  sed -n '4,13p' "$0" | sed 's/^# \{0,1\}//'
  exit 2
fi
BUILT="$1"
HELPER="$(cd "$(dirname "$0")" && pwd)/update-helper.sh"
WORK=$(mktemp -d)
TARGET="$WORK/Applications/AJAZZ Battery Tray.app"
NEW="$WORK/download/AJAZZ Battery Tray.app"
trap 'pkill -f "$WORK/" || true; rm -rf "$WORK"' EXIT
fail() { echo "FAIL: $1"; exit 1; }
tag_of() { /usr/libexec/PlistBuddy -c 'Print :AJAZZReleaseTag' "$1/Contents/Info.plist"; }
running() { pgrep -f "$TARGET/Contents/MacOS/" > /dev/null; }
NEW_TAG=$(tag_of "$BUILT")

# Fresh old app (running) and a new copy waiting in "download".
prepare() {
  pkill -f "$WORK/" || true
  rm -rf "$WORK/Applications" "$WORK/download"
  mkdir -p "$WORK/Applications" "$WORK/download"
  ditto "$BUILT" "$TARGET"
  /usr/libexec/PlistBuddy -c 'Set :AJAZZReleaseTag v0.0.1-beta.1' "$TARGET/Contents/Info.plist"
  codesign --force --deep --sign - "$TARGET"
  ditto "$BUILT" "$NEW"
  open "$TARGET"
  for _ in $(seq 20); do running && break; sleep 0.5; done
  running || fail "old app did not start"
}

# Run the helper the way the app does, then quit the old app like
# NSApp.terminate would.
update() {
  local pid
  pid=$(pgrep -f "$TARGET/Contents/MacOS/" | head -n 1)
  sh "$HELPER" "$pid" "$NEW" "$TARGET" &
  local helper=$!
  sleep 1
  kill "$pid"
  wait "$helper"
}

backups() { ls -A "$WORK/Applications" | grep -c '^\.ajazz-backup' || true; }

prepare
update || fail "helper reported failure for a good update"
sleep 3
running || fail "new version does not keep running"
[ "$(tag_of "$TARGET")" = "$NEW_TAG" ] || fail "installed app does not have the new tag"
[ "$(backups)" = 0 ] || fail "backup left after a successful update"
echo "PASS: upgrade from v0.0.1-beta.1 to $NEW_TAG"

prepare
printf '#!/bin/sh\nexit 1\n' > "$NEW/Contents/MacOS/AJAZZBatteryTray"
chmod 755 "$NEW/Contents/MacOS/AJAZZBatteryTray"
if update; then fail "helper reported success for a version that quits"; fi
sleep 3
[ "$(tag_of "$TARGET")" = v0.0.1-beta.1 ] || fail "old app not restored"
running || fail "old app not started again after rollback"
[ "$(backups)" = 0 ] || fail "backup left after rollback"
echo "PASS: rollback when the new version quits at start"
