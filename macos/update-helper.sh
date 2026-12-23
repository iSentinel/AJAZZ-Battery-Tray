#!/bin/sh
# Replace the menu bar app with a verified new copy, then open it.
#
# Usage: update-helper.sh <pid> <new.app> <current.app>
#   <pid>          process of the running app; the helper waits until it quits
#   <new.app>      unpacked and verified new version
#   <current.app>  installed app that will be replaced
#
# The old app is moved into a new backup folder with a random name next
# to it. If moving the new app, opening it, or keeping it running for a
# few seconds fails, the old app is put back and opened again. The backup
# is deleted only after the new app is confirmed running.
# Tests may set AJAZZ_OPEN (replaces "open"), AJAZZ_CHECK (replaces the
# "is it running" check) and AJAZZ_CONFIRM_SECONDS (default 5).
set -u
if [ "$#" -ne 3 ]; then
  sed -n '4,7p' "$0" | sed 's/^# \{0,1\}//'
  exit 2
fi
pid=$1 new=$2 target=$3
opener=${AJAZZ_OPEN:-/usr/bin/open}
confirm_seconds=${AJAZZ_CONFIRM_SECONDS:-5}

# True while the app at $1 has a running process.
is_running() {
  if [ -n "${AJAZZ_CHECK:-}" ]; then
    "$AJAZZ_CHECK" "$1"
  else
    pgrep -f "$1/Contents/MacOS/" > /dev/null
  fi
}

# Wait up to one minute for the running app to quit.
tries=0
while kill -0 "$pid" 2>/dev/null; do
  tries=$((tries + 1))
  [ "$tries" -le 120 ] || exit 1
  sleep 0.5
done

backup=$(mktemp -d "$(dirname "$target")/.ajazz-backup.XXXXXX") || exit 1
name=$(basename "$target")

restore() {
  # Put the old app back and start it, so the menu bar icon returns.
  rm -rf "$target"
  mv "$backup/$name" "$target" && rmdir "$backup"
  "$opener" "$target"
  exit 1
}

if ! mv "$target" "$backup/$name"; then
  rmdir "$backup"
  exit 1
fi
mv "$new" "$target" || restore
"$opener" "$target" || restore
# Health check: the new version must still run after a short while.
sleep "$confirm_seconds"
is_running "$target" || restore
rm -rf "$backup"
