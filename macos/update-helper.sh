#!/bin/sh
# Replace the menu bar app with a verified new copy, then open it.
#
# Usage: update-helper.sh <pid> <new.app> <current.app>
#   <pid>          process of the running app; the helper waits until it quits
#   <new.app>      unpacked and verified new version
#   <current.app>  installed app that will be replaced
#
# The old app is moved into a new backup folder with a random name next
# to it. If moving the new app or opening it fails, the old app is put
# back and opened again. The backup is deleted only after the new app
# was opened. Set AJAZZ_OPEN to replace "open" in tests.
set -u
if [ "$#" -ne 3 ]; then
  sed -n '4,7p' "$0" | sed 's/^# \{0,1\}//'
  exit 2
fi
pid=$1 new=$2 target=$3
opener=${AJAZZ_OPEN:-/usr/bin/open}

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
rm -rf "$backup"
