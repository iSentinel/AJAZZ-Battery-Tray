"""Qualify local review CLI process contracts without publishing or executing assets."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from test_verify_installer_candidate import SOURCE, artifact, bootstrap
from verify_installer_candidate import digest

TOOLS = Path(__file__).resolve().parent


class ReleaseReviewCliContracts(unittest.TestCase):
    """Use synthetic files, closed stdin and real local CLI entrypoints."""

    def invoke(self, name: str, code: int, marker: str, *args: str) -> None:
        """Assert process outcomes and avoid disclosing local evidence paths."""
        result = subprocess.run(
            [sys.executable, str(TOOLS / (name + '.py')), *args],
            stdin=subprocess.DEVNULL, capture_output=True, text=True,
            encoding='utf-8', timeout=20, check=False)
        self.assertEqual(result.returncode, code, result.stdout + result.stderr)
        output = result.stdout + result.stderr
        self.assertIn(marker, output)
        self.assertNotIn('Traceback (most recent call last)', output)
        self.assertNotIn('PRIVATE_CANARY', output)

    def comparison_args(self, root: Path, right: bytes, output: Path) -> list[str]:
        """Create two inert installer ZIP fixtures with reviewed synthetic hashes."""
        left = artifact()
        first, second = root / 'first.zip', root / 'second.zip'
        first.write_bytes(left)
        second.write_bytes(right)
        return ['--profile', 'installer', '--source-sha', SOURCE,
                '--run-ids', '1', '2', '--first', str(first),
                '--first-sha256', digest(left), '--second', str(second),
                '--second-sha256', digest(right), '--output', str(output)]

    def test_build_comparison_exit_and_output(self) -> None:
        """Distinguish exact bytes, differing bytes and invalid evidence."""
        with tempfile.TemporaryDirectory(prefix='PRIVATE_CANARY-') as directory:
            root = Path(directory)
            for raw, code, status in ((artifact(), 0, 'MATCH'),
                                      (artifact(setup=bootstrap() + b'x'), 1, 'ASSET_DIFFERS')):
                out = root / (status + '.json')
                args = self.comparison_args(root, raw, out)
                self.invoke('compare_release_builds', code, status, *args)
                data = json.loads(out.read_text(encoding='utf-8'))
                self.assertEqual(data['result'], status)
                self.assertEqual(data['source_provenance'], 'CALLER_REVIEW_REQUIRED')
                original = out.read_bytes()
                self.invoke('compare_release_builds', 2, 'ERROR:', *args)
                self.assertEqual(out.read_bytes(), original)
            out = root / 'invalid.json'
            args = self.comparison_args(root, b'not a ZIP', out)
            self.invoke('compare_release_builds', 2, 'ERROR:', *args)
            self.assertFalse(out.exists())

    def test_catalog_export_and_invalid_coverage(self) -> None:
        """Export discovery only and refuse invalid coverage or occupied output."""
        with tempfile.TemporaryDirectory(prefix='PRIVATE_CANARY-') as directory:
            root = Path(directory)
            out = root / 'catalog.json'
            args = ('--output', str(out))
            self.invoke('export_offline_qa_catalog', 0, 'no acceptance inferred', *args)
            data = json.loads(out.read_text(encoding='utf-8'))
            self.assertIn(self.id(), data['unittest_ids'])
            self.assertEqual(data['hardware'], 'NOT_RUN')
            self.assertEqual(data['observations'], 'NOT_COLLECTED')
            original = out.read_bytes()
            self.invoke('export_offline_qa_catalog', 2, 'FAIL:', *args)
            self.assertEqual(out.read_bytes(), original)
            invalid = root / 'invalid.json'
            self.invoke('export_offline_qa_catalog', 2, 'FAIL:', '--output', str(invalid),
                        '--verify-run', str(root / 'missing'))
            self.assertFalse(invalid.exists())

    def test_pinned_review_rejects_substitution(self) -> None:
        """Exercise real fail-closed review paths, not mocked release approval."""
        with tempfile.TemporaryDirectory(prefix='PRIVATE_CANARY-') as directory:
            root = Path(directory)
            invalid = root / 'evidence.zip'
            invalid.write_bytes(b'synthetic invalid evidence')
            output = root / 'review.json'
            args = ['--normalized-evidence', str(invalid), '--output', str(output)]
            for profile in ('windows', 'universal', 'high-sierra'):
                args.extend([f'--{profile}-archive', str(invalid)])
            self.invoke('review_beta61_admission', 2, 'FAIL:', *args,
                        '--checklist-dir', directory)
            self.assertFalse(output.exists())
            for profile in ('windows', 'universal', 'high-sierra'):
                args.extend([f'--{profile}-package', str(invalid)])
            sidecars = root / 'checksums'
            self.invoke('review_normalized_package_set', 2, 'FAIL:', *args,
                        '--license', str(invalid), '--checksum-dir', str(sidecars))
            self.assertFalse(output.exists())
            self.assertFalse(sidecars.exists())


if __name__ == '__main__':
    unittest.main()
