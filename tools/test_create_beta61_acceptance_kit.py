"""Test the exact blank acceptance kit without native binary fixtures."""

import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from create_beta61_acceptance_kit import encoded_forms, forms, main, stage
from review_beta61_admission import normalized_plan
from verify_hardware_acceptance_set import ARCHIVE_PROFILES


def synthetic_candidate(raw: bytes, sha: str, source: str, profile: str) -> dict:
    """Provide mocked inventory results for the three exact archive paths."""
    edition = 'windows' if profile.startswith('windows-') else profile
    key = 'app_sha256' if edition == 'windows' else 'inner_archive_sha256'
    return {'source_sha': source, 'archive_sha256': sha, 'profile': profile,
            key: normalized_plan()['assets'][edition]['release_asset_sha256']}


def records() -> dict:
    """Provide the exact six filenames with synthetic record contents."""
    return {'interactive-checklist.json': {'fixture': True}, **{
        profile + '.checklist.json': {'fixture': 'é'}
        for profiles in ARCHIVE_PROFILES.values() for profile in profiles}}


class BlankKitTests(unittest.TestCase):
    """Require all pinned inputs, no assumed passes and no overwritten forms."""

    def test_blank_coverage(self) -> None:
        """Generate five hardware profiles and one interactive baseline."""
        archives = {edition: Path(edition) for edition in ARCHIVE_PROFILES}
        with patch('create_beta61_acceptance_kit.normalized_identity', return_value={
                'setup_sha256': 'a' * 64}), patch(
                'create_beta61_acceptance_kit.read_local', return_value=b'fixture'), patch(
                'create_beta61_acceptance_kit.candidate', side_effect=synthetic_candidate) as parse:
            rows = forms(b'fixture', archives)
        self.assertEqual(parse.call_count, 3)
        self.assertEqual(len(rows), 6)
        self.assertEqual(sum(len(row['cases']) for row in rows.values()), 63)
        self.assertTrue(all(case == {'status': 'NOT_RUN', 'observation': ''}
                            for row in rows.values() for case in row['cases'].values()))
        self.assertEqual(len(rows['interactive-checklist.json']['cases']), 6)

    def test_invalid_identity(self) -> None:
        """Reject a substituted application identity and incomplete input sets."""
        archives = {edition: Path(edition) for edition in ARCHIVE_PROFILES}
        with patch('create_beta61_acceptance_kit.normalized_identity', return_value={}), patch(
                'create_beta61_acceptance_kit.read_local', return_value=b'fixture'), patch(
                'create_beta61_acceptance_kit.candidate', return_value={'app_sha256': 'wrong'}):
            with self.assertRaises(ValueError):
                forms(b'fixture', archives)
            with self.assertRaises(ValueError):
                forms(b'fixture', {})

    def test_output_preservation(self) -> None:
        """Do not overwrite an operator's existing checklist directory."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / 'kit'
            stage(records(), root)
            original = (root / 'interactive-checklist.json').read_bytes()
            with self.assertRaises(FileExistsError):
                stage(records(), root)
            self.assertEqual((root / 'interactive-checklist.json').read_bytes(), original)

    def test_prevalidate_all_forms(self) -> None:
        """Reject invalid names, extent or serialization before creating output."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / 'kit'
            good = records()
            for bad in ({**good, '../outside.json': {}},
                        {**good, 'interactive-checklist.json': {'x': float('nan')}},
                        {**good, 'interactive-checklist.json': {'x': object()}}):
                with self.assertRaises((ValueError, TypeError)):
                    stage(bad, root)
                self.assertFalse(root.exists())
            with patch('create_beta61_acceptance_kit.MAX_EVIDENCE', 4):
                with self.assertRaises(ValueError):
                    stage(good, root)
            self.assertFalse(root.exists())
            payload = encoded_forms(good)
            for name, raw in payload.items():
                expected = (json.dumps(good[name], indent=2, sort_keys=True) + '\n')
                self.assertEqual(raw, expected.replace('\n', os.linesep).encode('utf-8'))

    def test_write_failure_cleanup(self) -> None:
        """An ordinary later creation failure leaves no partial kit."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / 'kit'
            original = Path.open

            def fail(path: Path, *args: object, **kwargs: object) -> object:
                """Inject failure after the first exclusive file creation."""
                if path.name == 'interactive-checklist.json':
                    raise OSError('synthetic write failure')
                return original(path, *args, **kwargs)

            with patch.object(Path, 'open', fail):
                with self.assertRaises(OSError):
                    stage(records(), root)
            self.assertFalse(root.exists())
            stage(records(), root)
            self.assertEqual(set(p.name for p in root.iterdir()), set(records()))

    def test_unexpected_file_preserved(self) -> None:
        """Do not recursively delete an unexpected file after a staging error."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / 'kit'
            original = Path.open

            def conflict(path: Path, *args: object, **kwargs: object) -> object:
                """Simulate an unrelated file appearing during staging."""
                if path.name == 'interactive-checklist.json':
                    with original(root / 'operator.txt', 'xb') as stream:
                        stream.write(b'keep')
                    raise OSError('synthetic conflict')
                return original(path, *args, **kwargs)

            with patch.object(Path, 'open', conflict):
                with self.assertRaises(OSError):
                    stage(records(), root)
            self.assertEqual(set(p.name for p in root.iterdir()), {'operator.txt'})
            self.assertEqual((root / 'operator.txt').read_bytes(), b'keep')

    def test_failed_input_no_output(self) -> None:
        """An invalid input must fail before the output directory is created."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            evidence = root / 'evidence.zip'
            evidence.write_bytes(b'wrong')
            output = root / 'kit'
            args = ['--normalized-evidence', str(evidence), '--output-dir', str(output)]
            for edition in ARCHIVE_PROFILES:
                args.extend(['--' + edition + '-archive', edition])
            self.assertEqual(main(args), 2)
            self.assertFalse(output.exists())


if __name__ == '__main__':
    unittest.main()
