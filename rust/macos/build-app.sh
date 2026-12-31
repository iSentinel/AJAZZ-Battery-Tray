#!/bin/bash
# Pack the built tray program as a macOS app that starts with a double click.
set -euo pipefail

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  cat <<'HELP'
Usage: bash rust/macos/build-app.sh

Packs rust/target/release/ajazz-tray as "AJAZZ Battery Tray Rust.app" and
writes rust/target/macos/ajazz-rust-app-macos-intel-10.13.zip.
Runs on macOS only. Build the program first:

  cd rust
  MACOSX_DEPLOYMENT_TARGET=10.13 cargo build -p ajazz-tray --release --locked
HELP
  exit 0
fi

RUST="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$RUST/target/macos"
APP="$OUT/AJAZZ Battery Tray Rust.app"
ZIP="$OUT/ajazz-rust-app-macos-intel-10.13.zip"
PLIST="$APP/Contents/Info.plist"

rm -rf "$OUT"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m 755 "$RUST/target/release/ajazz-tray" "$APP/Contents/MacOS/ajazz-tray"
install -m 644 "$RUST/crates/ajazz-tray/assets/ajazz-tray.icns" "$APP/Contents/Resources/"
install -m 644 "$RUST/../LICENSE" "$APP/Contents/Resources/LICENSE.txt"
# Licence of the font used for the panel on the dock screen.
install -m 644 "$RUST/crates/ajazz-core/fonts/OFL.txt" \
  "$APP/Contents/Resources/LICENSE-Inter-font.txt"

# All crates share the version written in the main Cargo.toml.
VERSION="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$RUST/Cargo.toml" | head -1)"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+ ]] || { echo "FAIL: no version found"; exit 1; }
install -m 644 "$RUST/macos/Info.plist" "$PLIST"
for key in CFBundleShortVersionString CFBundleVersion; do
  # macOS accepts numbers and dots only, so "-beta.1" and the like go.
  /usr/libexec/PlistBuddy -c "Set :$key ${VERSION%%-*}" "$PLIST"
done
plutil -lint "$PLIST"

# Signed without a certificate: the content is sealed, the maker unknown.
codesign --force --sign - "$APP"
codesign --verify --strict --verbose "$APP"
ditto -c -k --keepParent "$APP" "$ZIP"
echo "PASS: $ZIP"
