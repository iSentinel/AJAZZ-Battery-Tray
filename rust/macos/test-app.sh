#!/bin/bash
# Start the packed macOS app, and its window, to see that both keep running.
set -euo pipefail

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  cat <<'HELP'
Usage: bash rust/macos/test-app.sh

Unpacks the archive written by build-app.sh into a new folder, starts the
app the way a double click does, opens its window and closes both again.
Runs on macOS only and needs a signed-in desktop. For build machines: it
stops when the program already runs for this user.
HELP
  exit 0
fi

ZIP="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/target/macos/ajazz-rust-app-macos-intel-10.13.zip"
# The real path: macOS reaches its temporary folder through a link.
FOLDER="$(cd "$(mktemp -d)" && pwd -P)"
APP="$FOLDER/AJAZZ Battery Tray Rust.app"
PROGRAM="$APP/Contents/MacOS/ajazz-tray"

if pgrep -x ajazz-tray > /dev/null; then
  echo "FAIL: ajazz-tray runs already; close it first"
  exit 1
fi

# Close what this test started and remove its folder, also after a failure.
clean_up() {
  pkill -f "$PROGRAM" || true
  rm -rf "$FOLDER"
}
trap clean_up EXIT

ditto -x -k "$ZIP" "$FOLDER"
codesign --verify --strict "$APP"

open "$APP"
sleep 15
pgrep -f "$PROGRAM" > /dev/null || { echo "FAIL: the app closed by itself"; exit 1; }
echo "PASS: the app runs"

# The window reads what to show from its input and closes when that ends.
{ printf 'interval=30\nstartup=false\napi=false\n\n'; sleep 15; } | "$PROGRAM" --window &
WINDOW=$!
sleep 10
kill -0 "$WINDOW" 2> /dev/null || { echo "FAIL: the window closed by itself"; exit 1; }
wait "$WINDOW" || { echo "FAIL: the window ended with an error"; exit 1; }
echo "PASS: the window opens and closes"
