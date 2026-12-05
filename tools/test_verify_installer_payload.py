"""Regression checks for exact independently extracted file inventories."""

import hashlib
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from verify_installer_payload import APP, ICONS, payload, file_digest, file_digest_size


def fixture(root: Path) -> tuple[Path, Path, str]:
    """Create a synthetic five-file payload and reference icon directory."""
    extracted, refs = root / 'extracted', root / 'refs'
    (extracted / 'app/Icons').mkdir(parents=True)
    refs.mkdir()
    (extracted / APP).write_bytes(b'synthetic app')
    for name in ICONS:
        (refs / name).write_bytes(name.encode())
        (extracted / 'app/Icons' / name).write_bytes(name.encode())
    return extracted, refs, hashlib.sha256(b'synthetic app').hexdigest()


class PayloadVerificationTests(unittest.TestCase):
    """The declared file list and each digest must agree."""

    def test_exact_files(self) -> None:
        """Match all five files, no claim about the setup engine."""
        with tempfile.TemporaryDirectory() as directory:
            extracted, refs, app = fixture(Path(directory))
            self.assertEqual(len(payload(extracted, refs, app)), 5)

    def test_mismatched_app_and_icon(self) -> None:
        """Reject changed app or source icon."""
        with tempfile.TemporaryDirectory() as directory:
            extracted, refs, app = fixture(Path(directory))
            with self.assertRaises(ValueError):
                payload(extracted, refs, '0' * 64)
            (extracted / 'app/Icons' / ICONS[0]).write_bytes(b'changed')
            with self.assertRaises(ValueError):
                payload(extracted, refs, app)

    def test_unexpected_and_missing_entries(self) -> None:
        """Reject extra files, missing files and unexpected empty directories."""
        with tempfile.TemporaryDirectory() as directory:
            extracted, refs, app = fixture(Path(directory))
            extra = extracted / 'extra'
            extra.mkdir()
            with self.assertRaises(ValueError):
                payload(extracted, refs, app)
            extra.rmdir()
            (extracted / 'app/Icons' / ICONS[0]).unlink()
            with self.assertRaises(ValueError):
                payload(extracted, refs, app)

    def test_streaming_digest_and_link_rejection(self) -> None:
        """Keep multi-chunk hashing and refuse multiply linked inputs."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path, alias = root / 'payload', root / 'alias'
            raw = b'x' * (1024 * 1024 + 1)
            path.write_bytes(raw)
            self.assertEqual(file_digest(path, len(raw)), hashlib.sha256(raw).hexdigest())
            with self.assertRaises(ValueError):
                file_digest(path, len(raw) - 1)
            os.link(path, alias)
            for linked in (path, alias):
                with self.assertRaises(ValueError):
                    file_digest(linked, len(raw))

    def test_digest_and_size_from_same_stream(self) -> None:
        """Return the actual multi-chunk byte count and retain digest-only API."""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'payload'
            raw = b'x' * (1024 * 1024) + b'last'
            path.write_bytes(raw)
            expected = hashlib.sha256(raw).hexdigest()
            self.assertEqual(file_digest_size(path, len(raw)), (expected, len(raw)))
            self.assertEqual(file_digest(path, len(raw)), expected)
            with self.assertRaises(ValueError):
                file_digest_size(path, len(raw) - 1)
            path.write_bytes(b'')
            with self.assertRaises(ValueError):
                file_digest_size(path, len(raw))

    def test_digest_path_replaced_after_read(self) -> None:
        """Refuse a same-size replacement after hashing the opened descriptor."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path, replacement = root / 'payload', root / 'replacement'
            path.write_bytes(b'first')
            replacement.write_bytes(b'other')
            original, calls = Path.lstat, 0

            def observed(target: Path) -> os.stat_result:
                """Replace the path at the final identity check."""
                nonlocal calls
                if target == path:
                    calls += 1
                    if calls == 2:
                        path.rename(root / 'previous')
                        replacement.rename(path)
                return original(target)

            with patch.object(Path, 'lstat', observed), self.assertRaisesRegex(
                    ValueError, 'payload path changed during read'):
                file_digest(path, 5)
            self.assertEqual(calls, 2)

    def test_symlink_and_size(self) -> None:
        """Reject links and excessive files without following a final link."""
        with tempfile.TemporaryDirectory() as directory:
            extracted, refs, app = fixture(Path(directory))
            with self.assertRaises(ValueError):
                file_digest(extracted / APP, 1)
            path = extracted / 'app/Icons' / ICONS[0]
            path.unlink()
            try:
                path.symlink_to(refs / ICONS[0])
            except (OSError, NotImplementedError):
                self.skipTest('symlinks unavailable')
            with self.assertRaises(ValueError):
                payload(extracted, refs, app)


if __name__ == '__main__':
    unittest.main()
