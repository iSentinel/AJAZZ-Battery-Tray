#!/bin/sh
# Build a Debian/Ubuntu package (.deb) of ajazz-linux.
#
# Usage: packaging/build_deb.sh [OUTPUT_DIR]
#   Run from the "linux" folder. OUTPUT_DIR defaults to "dist".
#   Needs only dpkg-deb (present on every Debian-based system).
#
# Install the result with: sudo apt install ./dist/ajazz-linux_*.deb
# The package puts:
#   /usr/lib/python3/dist-packages/ajazz_linux   program code
#   /usr/bin/ajazz-linux                         command
#   /usr/lib/udev/rules.d/70-ajazz-dock.rules    dock access rule
#   /usr/lib/systemd/user/ajazz-linux.service    optional background service
#   /usr/share/applications/ajazz-linux*.desktop  menu entries (tray, window)
#   /usr/share/plasma/plasmoids/org.ajazz.battery  Plasma 6 panel widget
#   /usr/libexec/ajazz-linux/install-update      root helper for updates
#   /usr/share/polkit-1/actions/...policy          lets pkexec run that helper
#   /usr/share/ajazz-linux/release-signers         public release signing key
set -eu

if [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
    sed -n '2,18p' "$0" | sed 's/^# \{0,1\}//'
    exit 0
fi

OUT="${1:-dist}"
VERSION=$(sed -n 's/^__version__ = "\(.*\)"/\1/p' ajazz_linux/__init__.py)
ROOT=$(mktemp -d)
trap 'rm -rf "$ROOT"' EXIT

# Program code (without compiled caches) and the start command.
mkdir -p "$ROOT/usr/lib/python3/dist-packages" "$ROOT/usr/bin"
cp -r ajazz_linux "$ROOT/usr/lib/python3/dist-packages/"
find "$ROOT" -name __pycache__ -type d -prune -exec rm -rf {} +
printf '#!/usr/bin/python3\nfrom ajazz_linux.cli import main\nraise SystemExit(main())\n' \
    > "$ROOT/usr/bin/ajazz-linux"
chmod 755 "$ROOT/usr/bin/ajazz-linux"

# System files. The service normally points to ~/.local/bin; in the
# package the command lives in /usr/bin.
install -D -m 644 udev/70-ajazz-dock.rules \
    "$ROOT/usr/lib/udev/rules.d/70-ajazz-dock.rules"
for entry in ajazz-linux-tray.desktop ajazz-linux.desktop; do
    install -D -m 644 "desktop/$entry" "$ROOT/usr/share/applications/$entry"
done
install -d "$ROOT/usr/lib/systemd/user"
sed 's|%h/.local/bin/ajazz-linux|/usr/bin/ajazz-linux|' \
    systemd/ajazz-linux.service > "$ROOT/usr/lib/systemd/user/ajazz-linux.service"

# Update helper: fixed root-owned program that pkexec may run, its polkit
# rule and the public release key it trusts (see packaging/install-update).
install -D -m 755 packaging/install-update \
    "$ROOT/usr/libexec/ajazz-linux/install-update"
install -D -m 644 packaging/polkit/io.github.isentinel.ajazz-linux.policy \
    "$ROOT/usr/share/polkit-1/actions/io.github.isentinel.ajazz-linux.policy"
install -D -m 644 packaging/release-signers \
    "$ROOT/usr/share/ajazz-linux/release-signers"

# Plasma widget (used only on KDE Plasma 6).
install -d "$ROOT/usr/share/plasma/plasmoids"
cp -r plasma/org.ajazz.battery "$ROOT/usr/share/plasma/plasmoids/"

# Package description and the step that applies the udev rule.
mkdir -p "$ROOT/DEBIAN"
sed "s/@VERSION@/$VERSION/" packaging/control > "$ROOT/DEBIAN/control"
install -m 755 packaging/postinst "$ROOT/DEBIAN/postinst"

mkdir -p "$OUT"
dpkg-deb --root-owner-group --build "$ROOT" "$OUT/ajazz-linux_${VERSION}_all.deb"
