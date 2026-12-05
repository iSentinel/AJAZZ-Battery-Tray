"""Synthetic local payload staging and refusal tests."""

import io
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from stage_local_inno674_payload import EXE, checkout, stage, stage_payload
from validate_scoped_sbom_schema import digest
from verify_hardware_acceptance import ICONS

SOURCE = 'a' * 40


class LocalPayloadTests(unittest.TestCase):
    """Preserve exact source icons and refuse to overwrite a staged app."""

    def setUp(self) -> None:
        """Create a synthetic portable archive and matching source assets."""
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        assets = self.root / 'src/AjazzBatteryTray/Assets'
        assets.mkdir(parents=True)
        out = io.BytesIO()
        with zipfile.ZipFile(out, 'w') as archive:
            archive.writestr(EXE, b'synthetic app')
            for name in ICONS:
                data = name.encode()
                archive.writestr(name, data)
                (assets / Path(name).name).write_bytes(data)
        self.raw = out.getvalue()

    def stage(self, sha: str | None = None) -> dict:
        """Mock only native inventory and checkout, not archive or staging checks."""
        with patch('stage_local_inno674_payload.checkout'), patch(
                'verify_hardware_acceptance.windows',
                return_value={'app_sha256': digest(b'synthetic app')}):
            return stage(self.raw, sha or digest(self.raw), SOURCE, self.root)

    def test_exact_staging_and_no_overwrite(self) -> None:
        """Stage only the EXE and preserve existing output on repeat."""
        result = self.stage()
        target = self.root / 'dist/app'
        self.assertEqual(result['app_sha256'], digest(b'synthetic app'))
        self.assertEqual(list(target.iterdir()), [target / EXE])
        with self.assertRaises(FileExistsError):
            self.stage()
        self.assertEqual((target / EXE).read_bytes(), b'synthetic app')

    def test_payload_verification_failure_cleanup(self) -> None:
        """Remove only the current attempt after the written digest differs."""
        dist = self.root / 'dist'
        for existing in (False, True):
            if existing:
                dist.mkdir()
                (dist / 'operator.txt').write_bytes(b'keep')
            with patch('stage_local_inno674_payload.file_digest_size',
                       return_value=('f' * 64, 13)):
                with self.assertRaisesRegex(ValueError, 'staged payload identity'):
                    self.stage()
            self.assertFalse((dist / 'app').exists())
            self.assertEqual(dist.exists(), existing)
        self.assertEqual((dist / 'operator.txt').read_bytes(), b'keep')
        self.stage()
        self.assertEqual((dist / 'app' / EXE).read_bytes(), b'synthetic app')

    def test_partial_write_failure_cleanup(self) -> None:
        """Detect a partial write and preserve unexpected files on failure."""
        dist = self.root / 'dist'
        original = Path.open

        class PartialWriter:
            """Use the real descriptor but simulate a short binary write."""

            def __init__(self, stream: object) -> None:
                """Retain the real exclusive output stream."""
                self.stream = stream

            def __enter__(self) -> object:
                return self

            def __exit__(self, *args: object) -> None:
                self.stream.close()

            def fileno(self) -> int:
                """Expose the original file descriptor."""
                return self.stream.fileno()

            def write(self, data: bytes) -> int:
                """Emit only two bytes and simulate an unrelated file."""
                self.stream.write(data[:2])
                (dist / 'app' / 'operator.txt').write_bytes(b'keep')
                return 2

        def open_partial(path: Path, *args: object, **kwargs: object) -> object:
            """Wrap only the newly created staged EXE."""
            stream = original(path, *args, **kwargs)
            return PartialWriter(stream) if path.name == EXE else stream

        with patch.object(Path, 'open', open_partial):
            with self.assertRaisesRegex(OSError, 'incomplete payload write'):
                stage_payload(dist, b'synthetic app', digest(b'synthetic app'))
        self.assertEqual(list((dist / 'app').iterdir()), [dist / 'app' / 'operator.txt'])
        self.assertEqual((dist / 'app' / 'operator.txt').read_bytes(), b'keep')

    def test_wrong_archive_or_icon(self) -> None:
        """Reject invalid archive hash or different source icon before writing."""
        with self.assertRaises(ValueError):
            self.stage('f' * 64)
        (self.root / 'src/AjazzBatteryTray/Assets/AppIcon.ico').write_bytes(b'changed')
        with self.assertRaises(ValueError):
            self.stage()
        self.assertFalse((self.root / 'dist').exists())

    def test_dirty_or_wrong_checkout(self) -> None:
        """Require the exact clean tracked source before accepting local input."""
        for values in ((str(self.root), 'b' * 40),
                       (str(self.root), SOURCE, ' M installer/file')):
            with patch('stage_local_inno674_payload.subprocess.check_output',
                       side_effect=values), self.assertRaises(ValueError):
                checkout(self.root, SOURCE)

    def test_unsafe_dist(self) -> None:
        """Reject a directory symlink before staging any payload."""
        other = self.root / 'other'
        other.mkdir()
        try:
            (self.root / 'dist').symlink_to(other, target_is_directory=True)
        except OSError:
            self.skipTest('symlink unavailable')
        with self.assertRaises(ValueError):
            self.stage()
        self.assertEqual(list(other.iterdir()), [])


if __name__ == '__main__':
    unittest.main()
