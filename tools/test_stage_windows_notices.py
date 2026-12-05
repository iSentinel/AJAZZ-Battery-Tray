"""Check reviewed notice staging without requiring real NuGet inputs."""

import json
import tempfile
import os
from pathlib import Path
import unittest
from unittest.mock import patch

from inventory_dotnet_bundle import BundleError
from inventory_dotnet_pack_licenses import PACKS
from run_offline_qa import read_bounded_file
from stage_windows_notices import PACKAGE_NOTICES, ROOT, repository_notices, stage


def fake_collect(raw: bytes, kind: str) -> tuple[dict, dict]:
    """Return synthetic package notice inputs."""
    return {'package': kind}, {name: raw for name in PACKAGE_NOTICES[kind]}


class WindowsNoticeTests(unittest.TestCase):
    """Keep notice bytes exact, scope explicit, and output fail-closed."""

    def test_repository(self) -> None:
        """Require the four exact reviewed repository notices."""
        self.assertEqual(len(repository_notices(ROOT)), 4)

    def test_stage_and_no_replace(self) -> None:
        """Verify nine files and reject repeated staging."""
        with tempfile.TemporaryDirectory() as temp, patch(
                'stage_windows_notices.collect', side_effect=fake_collect):
            output = Path(temp) / 'notices'
            packs = dict.fromkeys(PACKS, b'exact notice')
            result = stage(packs, output)
            self.assertEqual(len(result['files']), 9)
            raw = (output / 'manifest.json').read_bytes()
            self.assertNotIn(b'\r\n', raw)
            self.assertTrue(raw.endswith(b'\n'))
            self.assertEqual((output / 'DotNet/host/license.txt').read_bytes(), b'exact notice')
            self.assertEqual(result['release_admission'], 'NOT_VERIFIED')
            self.assertEqual(result['distribution_compliance'], 'NOT_VERIFIED')
            with self.assertRaises(BundleError):
                stage(packs, output)

    def test_linked_staged_notice_rejected(self) -> None:
        """Do not publish a manifest when a staged notice gains a hardlink."""
        with tempfile.TemporaryDirectory() as temp, patch(
                'stage_windows_notices.collect', side_effect=fake_collect):
            output = Path(temp) / 'notices'
            alias = Path(temp) / 'alias'

            def linked(path: Path, limit: int) -> bytes:
                """Introduce a second link just before rereading the notice."""
                os.link(path, alias)
                return read_bounded_file(path, limit)

            with patch('stage_windows_notices.read_bounded_file', side_effect=linked):
                with self.assertRaises(ValueError):
                    stage(dict.fromkeys(PACKS, b'exact notice'), output)
            self.assertFalse((output / 'manifest.json').exists())

    def test_ordinary_write_failure_cleanup(self) -> None:
        """A failed later write removes only this attempt and permits retry."""
        with tempfile.TemporaryDirectory() as temp, patch(
                'stage_windows_notices.collect', side_effect=fake_collect):
            output = Path(temp) / 'notices'
            original = Path.open

            def fail(path: Path, *args: object, **kwargs: object) -> object:
                """Fail after at least one notice has been created."""
                if path.name == 'LZMA-SDK-7zC.txt':
                    raise OSError('synthetic write failure')
                return original(path, *args, **kwargs)

            with patch.object(Path, 'open', fail), self.assertRaises(OSError):
                stage(dict.fromkeys(PACKS, b'exact notice'), output)
            self.assertFalse(output.exists())
            result = stage(dict.fromkeys(PACKS, b'exact notice'), output)
            expected = (json.dumps(result, indent=2, sort_keys=True) + '\n').encode()
            self.assertEqual((output / 'manifest.json').read_bytes(), expected)
            self.assertEqual((output / 'manifest.json').stat().st_nlink, 1)
            self.assertFalse((output / '.manifest-staging').exists())

    def test_manifest_publication_failure(self) -> None:
        """Do not expose an incomplete marker or replace an unexpected file."""
        with tempfile.TemporaryDirectory() as temp, patch(
                'stage_windows_notices.collect', side_effect=fake_collect):
            root = Path(temp)
            packs = dict.fromkeys(PACKS, b'exact notice')
            with patch('stage_windows_notices.os.link', side_effect=OSError('unsupported')):
                with self.assertRaises(OSError):
                    stage(packs, root / 'unsupported')
            self.assertFalse((root / 'unsupported').exists())
            output = root / 'conflict'

            def conflict(source: Path, destination: Path) -> None:
                """Simulate a competing completion filename without replacing it."""
                destination.write_bytes(b'operator')
                raise FileExistsError('synthetic conflict')

            with patch('stage_windows_notices.os.link', side_effect=conflict):
                with self.assertRaises(FileExistsError):
                    stage(packs, output)
            self.assertEqual(list(output.iterdir()), [output / 'manifest.json'])
            self.assertEqual((output / 'manifest.json').read_bytes(), b'operator')

    def test_extra_entry_refused_and_preserved(self) -> None:
        """Reject a foreign entry before publishing the completion marker."""
        from stage_windows_notices import owned_file
        with tempfile.TemporaryDirectory() as temp, patch(
                'stage_windows_notices.collect', side_effect=fake_collect):
            output = Path(temp) / 'notices'

            def extra(path: Path, raw: bytes, created: list) -> None:
                """Introduce an unrelated file after an ordinary notice write."""
                owned_file(path, raw, created)
                if path.name == 'LZMA-SDK-7zC.txt':
                    (output / 'operator.txt').write_bytes(b'keep')

            with patch('stage_windows_notices.owned_file', side_effect=extra):
                with self.assertRaises(BundleError):
                    stage(dict.fromkeys(PACKS, b'exact notice'), output)
            self.assertEqual(list(output.iterdir()), [output / 'operator.txt'])
            self.assertEqual((output / 'operator.txt').read_bytes(), b'keep')

    def test_invalid_before_output(self) -> None:
        """Missing packages and altered repository bytes cannot produce a manifest."""
        with tempfile.TemporaryDirectory() as temp:
            output = Path(temp) / 'notices'
            with self.assertRaises(BundleError):
                stage({}, output)
            self.assertFalse(output.exists())
            with self.assertRaises(BundleError):
                stage(dict.fromkeys(PACKS, b'invalid'), output)
            self.assertFalse(output.exists())


if __name__ == '__main__':
    unittest.main()
