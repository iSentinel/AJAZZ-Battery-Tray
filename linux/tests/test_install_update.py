"""Tests for the root update helper ``packaging/install-update``.

The helper runs as a normal user here: ``AJAZZ_TEST_SIGNERS`` points it
to a test key, and ``apt-get``/``dpkg-query`` are small stand-in scripts.
Real ``ssh-keygen`` and ``dpkg-deb`` check signatures and packages.
"""

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HELPER = Path(__file__).resolve().parents[1] / "packaging" / "install-update"
TOOLS = all(shutil.which(tool) for tool in ("ssh-keygen", "dpkg-deb"))


@unittest.skipUnless(TOOLS, "ssh-keygen and dpkg-deb are needed")
@unittest.skipIf(os.geteuid() == 0, "the test key is refused for root")
class InstallUpdateTests(unittest.TestCase):
    """Signature, checksum, name, version and downgrade checks."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.dir = Path(folder.name)
        self.signers = self._key("release")
        self.deb = self._package("0.4.0b2")
        self.sums = self.dir / "SHA256SUMS"
        self._write_sums(self.deb)
        self._sign("release")
        bin_dir = self.dir / "bin"
        bin_dir.mkdir()
        self.apt_log = self.dir / "apt.log"
        self._tool(bin_dir / "apt-get", f'echo "$@" > "{self.apt_log}"')
        self.installed = self.dir / "installed"
        self.installed.write_text("0.4.0b1")
        self._tool(bin_dir / "dpkg-query", f'cat "{self.installed}"')
        self.path = f"{bin_dir}:/usr/bin:/bin"

    @staticmethod
    def _tool(path, body):
        path.write_text(f"#!/bin/sh\n{body}\n")
        path.chmod(0o755)

    def _key(self, name):
        """Create a signing key and a signer file trusting it."""
        key = self.dir / name
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "",
                        "-C", name, "-f", str(key)], check=True)
        public = " ".join(key.with_suffix(".pub").read_text().split()[:2])
        signers = self.dir / f"{name}.signers"
        signers.write_text(f'ajazz-release namespaces="ajazz-release" '
                           f"{public}\n")
        return signers

    def _package(self, version, name="ajazz-linux"):
        """Build a tiny .deb with the given package name and version."""
        root = self.dir / f"root-{name}-{version}"
        (root / "DEBIAN").mkdir(parents=True)
        (root / "DEBIAN" / "control").write_text(
            f"Package: {name}\nVersion: {version}\nArchitecture: all\n"
            "Maintainer: test <t@example.org>\nDescription: test\n")
        deb = self.dir / f"ajazz-linux_{version}_all.deb"
        subprocess.run(["dpkg-deb", "-Zgzip", "--root-owner-group",
                        "--build", str(root), str(deb)],
                       check=True, capture_output=True)
        return deb

    def _write_sums(self, deb):
        digest = subprocess.run(["sha256sum", str(deb)], check=True,
                                capture_output=True, text=True)
        self.sums.write_text(f"{digest.stdout.split()[0]}  {deb.name}\n")

    def _sign(self, key_name):
        sig = self.dir / "SHA256SUMS.sig"
        sig.unlink(missing_ok=True)
        subprocess.run(["ssh-keygen", "-q", "-Y", "sign", "-f",
                        str(self.dir / key_name), "-n", "ajazz-release",
                        str(self.sums)], check=True)
        return sig

    def _run(self, tag="v0.4.0-beta.2", deb=None, signers=None):
        env = {"PATH": self.path,
               "AJAZZ_TEST_SIGNERS": str(signers or self.signers)}
        return subprocess.run(
            ["sh", str(HELPER), str(deb or self.deb), str(self.sums),
             str(self.dir / "SHA256SUMS.sig"), tag],
            env=env, capture_output=True, check=False).returncode

    def test_signed_newer_package_is_installed(self):
        self.assertEqual(self._run(), 0)
        self.assertIn("install -y", self.apt_log.read_text())

    def test_package_changed_after_signing_is_refused(self):
        with open(self.deb, "ab") as handle:
            handle.write(b"extra")
        self.assertEqual(self._run(), 4)
        self.assertFalse(self.apt_log.exists())

    def test_changed_checksum_list_is_refused(self):
        self.sums.write_text(self.sums.read_text() + "\n")
        self.assertEqual(self._run(), 4)

    def test_signature_by_unknown_key_is_refused(self):
        other = self._key("other")
        self._sign("other")
        self.assertEqual(self._run(), 4)
        self.assertEqual(self._run(signers=other), 0)

    def test_wrong_name_version_or_tag_is_refused(self):
        self.assertEqual(self._run(tag="v0.4.0-beta.3"), 4)
        self.assertEqual(self._run(tag="0.4.0; reboot"), 2)
        evil = self._package("0.4.0b2", name="evil")
        self._write_sums(evil)
        self._sign("release")
        self.assertEqual(self._run(deb=evil), 4)

    def test_downgrade_is_refused(self):
        self.installed.write_text("0.4.0")
        self.assertEqual(self._run(), 4)
        self.assertFalse(self.apt_log.exists())

    def test_link_and_missing_key_are_refused(self):
        link = self.dir / "link.deb"
        link.symlink_to(self.deb)
        self.assertEqual(self._run(deb=link), 2)
        empty = self.dir / "empty.signers"
        empty.write_text("")
        self.assertEqual(self._run(signers=empty), 3)

    def test_failed_apt_get_reports_five(self):
        self._tool(self.dir / "bin" / "apt-get", "exit 100")
        self.assertEqual(self._run(), 5)


if __name__ == "__main__":
    unittest.main()
