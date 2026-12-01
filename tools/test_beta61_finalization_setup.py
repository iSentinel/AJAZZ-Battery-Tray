"""Protect the exact candidate build and JSON-only qualification scope."""

from pathlib import Path
import unittest

WORKFLOW = Path(__file__).resolve().parents[1] / (
    '.github/workflows/test-beta61-finalization-setup.yml')


class FinalizationSetupTests(unittest.TestCase):
    """Check workflow source contracts, not native execution results."""

    def test_exact_portable_and_source(self) -> None:
        """Retain the reviewed source, tree, archive and app identity."""
        text = WORKFLOW.read_text()
        for value in ('6d2226ddbe079a94f08ab3e0c0d72c1784bace9d',
                      '5171ca0a8b2075f78db74884d79b80ac9d1cecf9',
                      'actions/artifacts/15461377195/zip',
                      '543dfe43595803914054995e7181be0d314f54996055e34bf25f3a0bc1a2a06c',
                      '35daf2f453d61c42e6c386e8fc7d23698e057afa877d6b39771f84376235b4d7',
                      'stage_local_inno674_payload.py', 'persist-credentials: false'):
            self.assertIn(value, text)
        for forbidden in ('dotnet publish', 'f939fea', 'e7195b38', '91f8eea2'):
            self.assertNotIn(forbidden, text)

    def test_repeat_payload_and_lifecycle(self) -> None:
        """Verify two exact builds before lifecycle and signature observation."""
        text = WORKFLOW.read_text()
        for value in ('Get-AuthenticodeSignature', 'gh release verify-asset',
                      'verify_inno674_components.py', 'stage_windows_notices.py',
                      '--reproducible --dry-run', '--reproducible --compile',
                      'primary != repeat', 'locations(second, payload, files)',
                      'file_hashes(payload, files)', 'script_header(first)',
                      'Test-ProductNoticeUpgrade.ps1', '$clean.setup_sha256',
                      '$upgrade.setup_sha256', '$record.uninstaller_sha256'):
            self.assertIn(value, text)
        self.assertLess(text.index('primary != repeat'),
                        text.index('name: Verify product notice lifecycle'))
        self.assertLess(text.index('name: Exercise exact setup upgrade'),
                        text.index('name: Observe native signature'))

    def test_json_only_no_publication(self) -> None:
        """Never upload executable bytes or invoke release operations."""
        text = WORKFLOW.read_text()
        self.assertEqual(text.count('actions/upload-artifact@'), 1)
        upload = text.split('name: Retain exact finalization JSON evidence only', 1)[1]
        paths = [line.strip() for line in upload.splitlines() if 'runner.temp' in line]
        self.assertEqual(len(paths), 14)
        self.assertTrue(all(path.endswith('.json') for path in paths))
        for value in ('candidate-payload-replay.json', 'interactive-checklist.json',
                      'normalized-product-signatures.json', 'product-upgrade-lifecycle.json'):
            self.assertIn(value, upload)
        for forbidden in ('gh release create', 'gh release upload', 'contents: write'):
            self.assertNotIn(forbidden, text)
        self.assertIn('"installer_bytes_retained": False', text)
        self.assertIn('"release_admission": "NOT_VERIFIED"', text)


if __name__ == '__main__':
    unittest.main()
