#!/bin/sh
# End-to-end test of the Linux updater with real packages (CI, needs sudo).
#
# Usage: sh packaging/test-upgrade.sh     (run from the "linux" folder)
#
# Builds an old package (0.0.1b1), the current one and a broken newer one,
# signs their checksum list with a throw-away test key and runs the root
# helper /usr/libexec/ajazz-linux/install-update with sudo, as pkexec would:
#   - a changed package and a list signed by another key are refused;
#   - a signed newer package upgrades the old one, and the new command runs;
#   - a downgrade to the old package is refused;
#   - a package whose install fails leaves the working version in place.
# The test key replaces the installed release key only for this test.
set -eu
if [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
  sed -n '4,13p' "$0" | sed 's/^# \{0,1\}//'
  exit 0
fi
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
HELPER=/usr/libexec/ajazz-linux/install-update
SIGNERS=/usr/share/ajazz-linux/release-signers
NEW_VERSION=$(sed -n 's/^__version__ = "\(.*\)"/\1/p' ajazz_linux/__init__.py)
fail() { echo "FAIL: $1"; exit 1; }
installed() { dpkg-query -W -f='${Version}' ajazz-linux; }
tag_for() { echo "v$1" | sed -E 's/b([0-9]+)$/-beta.\1/'; }

# Build the package from a copy of this folder with another version.
build() {
  rm -rf "$WORK/src"
  cp -r . "$WORK/src"
  sed -i "s/^__version__ = .*/__version__ = \"$1\"/" "$WORK/src/ajazz_linux/__init__.py"
  if [ -n "${2:-}" ]; then
    printf '#!/bin/sh\nexit 1\n' > "$WORK/src/packaging/preinst"
    sed -i 's|install -m 755 packaging/postinst|install -m 755 packaging/preinst "$ROOT/DEBIAN/preinst"\ninstall -m 755 packaging/postinst|' \
      "$WORK/src/packaging/build_deb.sh"
  fi
  (cd "$WORK/src" && sh packaging/build_deb.sh "$WORK/$1" > /dev/null)
  echo "$WORK/$1/ajazz-linux_$1_all.deb"
}

# Write and sign the checksum list for one package with key $2.
sign() {
  (cd "$(dirname "$1")" && sha256sum "$(basename "$1")" > ajazz-linux-SHA256SUMS)
  rm -f "$(dirname "$1")/ajazz-linux-SHA256SUMS.sig"
  ssh-keygen -q -Y sign -f "$WORK/$2" -n ajazz-release "$(dirname "$1")/ajazz-linux-SHA256SUMS"
}

# Install the test key as the trusted release key (root-owned file).
trust_test_key() {
  echo "ajazz-release namespaces=\"ajazz-release\" $(cut -d' ' -f1,2 "$WORK/test.pub")" |
    sudo tee "$SIGNERS" > /dev/null
}

helper() {
  dir=$(dirname "$1")
  set +e
  sudo "$HELPER" "$1" "$dir/ajazz-linux-SHA256SUMS" "$dir/ajazz-linux-SHA256SUMS.sig" "$2" > /dev/null 2>&1
  code=$?
  set -e
  echo "$code"
}

ssh-keygen -q -t ed25519 -N "" -C test -f "$WORK/test"
ssh-keygen -q -t ed25519 -N "" -C other -f "$WORK/other"
OLD=$(build 0.0.1b1)
NEW=$(build "$NEW_VERSION")
BROKEN=$(build 9.9.9b1 broken)
# Start from the old version, also when a newer one is already installed.
sudo apt-get install -y --allow-downgrades "$OLD" > /dev/null
[ "$(installed)" = 0.0.1b1 ] || fail "old package not installed"
trust_test_key
NEW_TAG=$(tag_for "$NEW_VERSION")

sign "$NEW" other
[ "$(helper "$NEW" "$NEW_TAG")" = 4 ] || fail "list signed by another key was accepted"
sign "$NEW" test
cp "$NEW" "$WORK/changed.deb" && printf 'x' >> "$WORK/changed.deb"
mkdir "$WORK/changed" && mv "$WORK/changed.deb" "$WORK/changed/$(basename "$NEW")"
cp "$(dirname "$NEW")"/ajazz-linux-SHA256SUMS* "$WORK/changed/"
[ "$(helper "$WORK/changed/$(basename "$NEW")" "$NEW_TAG")" = 4 ] || fail "changed package was accepted"
[ "$(installed)" = 0.0.1b1 ] || fail "refused update changed the installed version"
echo "PASS: changed package and foreign signature refused"

[ "$(helper "$NEW" "$NEW_TAG")" = 0 ] || fail "signed newer package was not installed"
[ "$(installed)" = "$NEW_VERSION" ] || fail "upgrade did not reach $NEW_VERSION"
(cd / && ajazz-linux --help > /dev/null) || fail "upgraded command does not run"
echo "PASS: upgrade 0.0.1b1 -> $NEW_VERSION"

trust_test_key  # the new package installed the real release key again
sign "$OLD" test
[ "$(helper "$OLD" v0.0.1-beta.1)" = 4 ] || fail "downgrade was accepted"
sign "$BROKEN" test
[ "$(helper "$BROKEN" v9.9.9-beta.1)" = 5 ] || fail "failing install not reported"
[ "$(installed)" = "$NEW_VERSION" ] || fail "failed install changed the working version"
(cd / && ajazz-linux --help > /dev/null) || fail "command broken after failed install"
echo "PASS: downgrade refused; failed install keeps $NEW_VERSION"
sudo apt-get install -y --reinstall "$NEW" > /dev/null  # restore the real release key
