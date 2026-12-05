"""Test the exact notice transport contract with synthetic pinned manifests."""

import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from inventory_dotnet_bundle import BundleError
from verify_windows_notice_transport import (
    MAX_BYTES, NAMES, archive_bytes, archive_files, digest, read_zip, tree_files, verify_files,
)


def fixture() -> dict[str, bytes]:
    """Generate nine synthetic files and an explicit manifest."""
    files = {name: name.encode() for name in NAMES if name != 'manifest.json'}
    rows = [{'path': name, 'bytes': len(data), 'sha256': digest(data)}
            for name, data in sorted(files.items())]
    files['manifest.json'] = json.dumps({'files': rows,
                                        'release_admission': 'NOT_VERIFIED'}).encode()
    return files


class NoticeTransportTests(unittest.TestCase):
    """Verify transport without inferring legal compliance."""

    def test_zip_roundtrip(self) -> None:
        """Deterministic ZIP requires all exact bytes and rejects a suffix."""
        files = fixture()
        with patch('verify_windows_notice_transport.MANIFEST_SHA', digest(files['manifest.json'])):
            raw = archive_bytes(files)
            self.assertEqual(raw, archive_bytes(dict(reversed(list(files.items())))))
            self.assertEqual(archive_files(raw), files)
            with self.assertRaises(BundleError):
                archive_files(raw + b'x')

    def test_strict_pinned_manifest(self) -> None:
        """A matching synthetic pin does not permit ambiguous JSON."""
        files = fixture()
        raw = files['manifest.json']
        for invalid in (b'{"extra":NaN,' + raw[1:],
                        b'{"release_admission":"PASS",' + raw[1:],
                        b'{"extra":' + b'[' * 64 + b']' * 64 + b',' + raw[1:]):
            files['manifest.json'] = invalid
            with patch('verify_windows_notice_transport.MANIFEST_SHA', digest(invalid)):
                with self.assertRaises(BundleError):
                    verify_files(files)
        files['manifest.json'] = b'\xef\xbb\xbf' + raw
        with patch('verify_windows_notice_transport.MANIFEST_SHA', digest(files['manifest.json'])):
            self.assertEqual(verify_files(files)['notice_transport'], 'MATCH')

    def test_changed_or_missing(self) -> None:
        """Reject missing files, case aliases, or changed payloads."""
        files = fixture()
        with patch('verify_windows_notice_transport.MANIFEST_SHA', digest(files['manifest.json'])):
            self.assertEqual(verify_files(files)['release_admission'], 'NOT_VERIFIED')
            for name in ('AJAZZ/LICENSE', 'manifest.json'):
                bad = dict(files)
                bad[name] += b'x'
                with self.assertRaises(BundleError):
                    verify_files(bad)
                del bad[name]
                with self.assertRaises(BundleError):
                    verify_files(bad)

    def test_linked_notice_and_zip_rejected(self) -> None:
        """Reject hardlinks even when the notice bytes and size match."""
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tree = root / 'tree'
            path = tree / 'AJAZZ/LICENSE'
            path.parent.mkdir(parents=True)
            path.write_bytes(b'notice')
            alias = root / 'alias'
            self.assertEqual(read_zip(path), b'notice')
            self.assertEqual(tree_files(tree), {'AJAZZ/LICENSE': b'notice'})
            os.link(path, alias)
            for linked in (path, alias):
                with self.assertRaises(BundleError):
                    read_zip(linked)
            with self.assertRaises(BundleError):
                tree_files(tree)

    def test_zip_size_budget(self) -> None:
        """Keep the one MiB boundary and nonempty file requirement."""
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / 'notices.zip'
            path.write_bytes(b'')
            with self.assertRaises(BundleError):
                read_zip(path)
            raw = b'x' * MAX_BYTES
            path.write_bytes(raw)
            self.assertEqual(read_zip(path), raw)
            with path.open('ab') as stream:
                stream.write(b'x')
            with self.assertRaises(BundleError):
                read_zip(path)

    def test_tree(self) -> None:
        """Require exact directory contents and reject link substitution."""
        files = fixture()
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            for name, data in files.items():
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)
            self.assertEqual(tree_files(root), files)
            extra = root / 'extra'
            extra.mkdir()
            with self.assertRaises(BundleError):
                tree_files(root)
            extra.rmdir()
            path = root / 'AJAZZ/LICENSE'
            path.unlink()
            try:
                path.symlink_to(root / 'manifest.json')
            except OSError:
                return
            with self.assertRaises(BundleError):
                tree_files(root)


if __name__ == '__main__':
    unittest.main()
