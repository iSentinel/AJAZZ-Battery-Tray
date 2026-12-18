#!/bin/sh
# Offline test of update-helper.sh: replacement, rollback and cleanup.
# Runs on macOS and Linux; "open" is replaced by /usr/bin/true or false.
# Usage: sh macos/test-update-helper.sh
set -eu
export AJAZZ_CONFIRM_SECONDS=0 AJAZZ_CHECK=true
HELPER="$(cd "$(dirname "$0")" && pwd)/update-helper.sh"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
fail() { echo "FAIL: $1"; exit 1; }

# Fresh installed app "old" and a new copy "new" for every case.
setup() {
  rm -rf "$WORK/apps"
  mkdir -p "$WORK/apps/A.app" "$WORK/apps/download/A.app"
  echo old > "$WORK/apps/A.app/version"
  echo new > "$WORK/apps/download/A.app/version"
}
leftovers() { ls -A "$WORK/apps" | grep -c '^\.ajazz-backup' || true; }

setup
AJAZZ_OPEN=true sh "$HELPER" 999999 "$WORK/apps/download/A.app" "$WORK/apps/A.app" \
  || fail "successful update returned an error"
[ "$(cat "$WORK/apps/A.app/version")" = new ] || fail "new app not installed"
[ "$(leftovers)" = 0 ] || fail "backup kept after success"

setup
mkdir "$WORK/apps/.ajazz-backup.keep"   # an old backup must not get in the way
if AJAZZ_OPEN=false sh "$HELPER" 999999 "$WORK/apps/download/A.app" "$WORK/apps/A.app" \
  2>/dev/null; then fail "failed launch reported success"; fi
[ "$(cat "$WORK/apps/A.app/version")" = old ] || fail "old app not restored after failed launch"
[ "$(leftovers)" = 1 ] || fail "backup folder not cleaned after rollback"

setup
if AJAZZ_OPEN=true sh "$HELPER" 999999 "$WORK/apps/missing.app" "$WORK/apps/A.app" \
  2>/dev/null; then fail "missing new app reported success"; fi
[ "$(cat "$WORK/apps/A.app/version")" = old ] || fail "old app not restored after failed move"
[ "$(leftovers)" = 0 ] || fail "backup kept after failed move"

setup
if AJAZZ_OPEN=true AJAZZ_CHECK=false sh "$HELPER" 999999 "$WORK/apps/download/A.app" \
  "$WORK/apps/A.app" 2>/dev/null; then fail "app that quit at once reported success"; fi
[ "$(cat "$WORK/apps/A.app/version")" = old ] || fail "old app not restored after failed health check"
[ "$(leftovers)" = 0 ] || fail "backup kept after failed health check"

echo "PASS: update helper replaces, rolls back and cleans up"
