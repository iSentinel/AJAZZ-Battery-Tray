"""Tests for the update rules (no network is used)."""

import hashlib
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ajazz_linux import updater


def release(tag, draft=False, prerelease=False):
    """One entry of the GitHub release list."""
    return {"tag_name": tag, "draft": draft, "prerelease": prerelease}


class VersionTests(unittest.TestCase):
    """Tag parsing, the program version and the order of versions."""

    def test_parse_tag(self):
        self.assertEqual(updater.parse_tag("v0.4.0-beta.1"), (0, 4, 0, 1))
        self.assertEqual(updater.parse_tag("1.2.3"), (1, 2, 3, None))
        self.assertIsNone(updater.parse_tag("v0.4.0-highsierra.1"))
        self.assertIsNone(updater.parse_tag("../evil"))

    def test_installed_tag(self):
        self.assertEqual(updater.installed_tag("0.4.0b1"), "v0.4.0-beta.1")
        self.assertEqual(updater.installed_tag("1.0.0"), "v1.0.0")
        with self.assertRaises(updater.UpdateError):
            updater.installed_tag("dev")

    def test_order(self):
        key = updater.sort_key
        self.assertLess(key((0, 4, 0, 9)), key((0, 4, 0, 10)))
        self.assertLess(key((0, 4, 0, 1)), key((0, 4, 0, None)))


class ChoiceTests(unittest.TestCase):
    """Which release is offered."""

    RELEASES = [release("v0.4.0-beta.2"), release("v0.4.0-beta.9", True),
                release("v0.4.0-highsierra.1", prerelease=True),
                release("v0.3.9"), "not a release"]

    def test_beta_version_follows_betas(self):
        self.assertEqual(updater.newest_tag((0, 4, 0, 1), self.RELEASES),
                         "v0.4.0-beta.2")
        self.assertIsNone(updater.newest_tag((0, 4, 0, 2), self.RELEASES))

    def test_stable_version_skips_betas_and_prereleases(self):
        releases = self.RELEASES + [release("v1.0.0", prerelease=True)]
        self.assertIsNone(updater.newest_tag((0, 4, 0, None), releases))


class DownloadRuleTests(unittest.TestCase):
    """Checksum file, fixed addresses and trusted hosts."""

    def test_package_name_and_hash(self):
        digest = hashlib.sha256(b"x").hexdigest()
        name = updater.package_name("v0.4.0-beta.2")
        self.assertEqual(name, "ajazz-linux_0.4.0b2_all.deb")
        sums = (f"{digest}  ajazz-linux-source.tar.gz\n"
                f"{digest}  {name}\n")
        self.assertEqual(updater.package_hash(sums, name), digest)
        self.assertIsNone(updater.package_hash(sums + sums, name))
        self.assertIsNone(updater.package_hash(f"xyz  {name}", name))
        self.assertIsNone(updater.package_hash(sums, "other.deb"))

    def test_fixed_address(self):
        self.assertEqual(
            updater.download_url("v0.4.0-beta.2", "a.deb"),
            "https://github.com/iSentinel/AJAZZ-Battery-Tray/releases/"
            "download/v0.4.0-beta.2/a.deb")
        with self.assertRaises(updater.UpdateError):
            updater.download_url("../evil", "a.deb")

    def test_trusted_hosts(self):
        self.assertTrue(updater.is_trusted(
            "https://release-assets.githubusercontent.com/x"))
        self.assertFalse(updater.is_trusted("http://github.com/x"))
        self.assertFalse(updater.is_trusted("https://github.com.evil.org/x"))

    def test_source_checkout_is_not_a_deb_install(self):
        self.assertFalse(updater.installed_from_deb())

    def test_check_downloads_only_for_deb_install(self):
        listing = b'[{"tag_name": "v99.0.0", "draft": false, ' \
                  b'"prerelease": false}]'
        with mock.patch.object(updater, "fetch", return_value=listing), \
                mock.patch.object(updater, "installed_from_deb",
                                  return_value=False):
            update = updater.check()
        self.assertEqual(update, updater.Update("v99.0.0", None))
        self.assertTrue(update.page.endswith("/releases/tag/v99.0.0"))

    def test_failed_install_raises_and_cleans_up(self):
        folder = Path(tempfile.mkdtemp())
        package = folder / "ajazz-linux_9.0.0_all.deb"
        package.write_bytes(b"x")
        update = updater.Update("v9.0.0", package)
        failed = mock.Mock(returncode=126)
        with mock.patch.object(updater.subprocess, "run",
                               return_value=failed), \
                mock.patch.object(updater.os, "execv") as restart:
            with self.assertRaises(updater.UpdateError):
                updater.install_and_restart(update)
        restart.assert_not_called()
        self.assertFalse(folder.exists())


class ReleaseKeyTests(unittest.TestCase):
    """Automatic install stays off without a release key."""

    def test_signer_file(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder, "signers")
            self.assertFalse(updater.has_release_key(path))
            path.write_text("# comment only\n\n")
            self.assertFalse(updater.has_release_key(path))
            path.write_text('ajazz-release namespaces="x" ssh-ed25519 AAA\n')
            self.assertTrue(updater.has_release_key(path))

    def test_install_command_uses_fixed_helper(self):
        update = updater.Update("v1.0.0", Path("/x/ajazz-linux_1.0.0_all.deb"))
        self.assertEqual(updater.install_command(update), [
            "pkexec", "/usr/libexec/ajazz-linux/install-update",
            "/x/ajazz-linux_1.0.0_all.deb", "/x/ajazz-linux-SHA256SUMS",
            "/x/ajazz-linux-SHA256SUMS.sig", "v1.0.0"])


if __name__ == "__main__":
    unittest.main()
