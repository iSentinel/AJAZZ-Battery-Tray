"""Verify the remaining direct artifact readers reject linked local inputs."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from compare_job_cpu import read_run as read_job
from compare_tray_resources import read_rows
from inventory_dotnet_bundle import LIMIT as BUNDLE_LIMIT
from test_inventory_dotnet_bundle import fixture
from validate_scoped_sbom_schema import LIMIT as DOCUMENT_LIMIT, read

TOOLS = Path(__file__).resolve().parent


class DirectArtifactReaders(unittest.TestCase):
    """Exercise real CLI boundaries and shared reader behavior on local files."""

    def invoke(self, command: str, args: list[str], code: int, marker: str) -> None:
        """Require stable exit status and redact local paths on error."""
        result = subprocess.run(
            [sys.executable, str(TOOLS / (command + '.py')), *args],
            stdin=subprocess.DEVNULL, capture_output=True, text=True,
            encoding='utf-8', timeout=20, check=False)
        self.assertEqual(result.returncode, code, result.stdout + result.stderr)
        output = result.stdout + result.stderr
        self.assertIn(marker, output)
        self.assertNotIn('PRIVATE_CANARY', output)
        self.assertNotIn('Traceback', output)

    def test_dotnet_inventory_linked_input(self) -> None:
        """A valid inert bundle can be inventoried but its hardlinks are refused."""
        with tempfile.TemporaryDirectory(prefix='PRIVATE_CANARY-') as directory:
            root = Path(directory)
            path, alias, out = root / 'app.exe', root / 'alias.exe', root / 'out.json'
            path.write_bytes(fixture())
            self.assertEqual(BUNDLE_LIMIT, 256 * 1024 * 1024)
            self.invoke('inventory_dotnet_bundle', ['--exe', str(path), '--output', str(out)],
                        0, 'PASS: embedded bundle inventory')
            out.unlink()
            os.link(path, alias)
            for command in ('inventory_dotnet_bundle', 'inventory_dotnet_components'):
                for linked in (path, alias):
                    self.invoke(command, ['--exe', str(linked), '--output', str(out)], 2, 'ERROR:')
                    self.assertFalse(out.exists())

    def test_csv_and_sbom_reader_identity(self) -> None:
        """Reject the same file identity before any CSV or SBOM parsing."""
        with tempfile.TemporaryDirectory(prefix='PRIVATE_CANARY-') as directory:
            root = Path(directory)
            path, alias = root / 'input.txt', root / 'alias.txt'
            path.write_bytes(b'{}')
            self.assertEqual(read(path), b'{}')
            self.assertEqual(DOCUMENT_LIMIT, 2 * 1024 * 1024)
            os.link(path, alias)
            for linked in (path, alias):
                for reader in (lambda value: read_job(value, 'normal'), read_rows, read):
                    with self.assertRaisesRegex(ValueError, 'unlinked-to regular'):
                        reader(linked)
            alias.unlink()
            path.write_bytes(b'')
            with self.assertRaisesRegex(ValueError, 'document extent'):
                read(path)
            path.write_bytes(b' ' * DOCUMENT_LIMIT)
            self.assertEqual(len(read(path)), DOCUMENT_LIMIT)
            with path.open('ab') as stream:
                stream.write(b' ')
            with self.assertRaisesRegex(ValueError, 'exceeds limit'):
                read(path)

    def test_csv_cli_failure_redaction(self) -> None:
        """Malformed and missing CSV inputs remain exit one without paths."""
        with tempfile.TemporaryDirectory(prefix='PRIVATE_CANARY-') as directory:
            root = Path(directory)
            bad, missing = root / 'bad.csv', root / 'missing.csv'
            bad.write_text('invalid,header\n', encoding='utf-8')
            for command, flags in (('compare_job_cpu', ('--normal', '--isolated')),
                                   ('compare_tray_resources', ('--baseline', '--candidate'))):
                for path in (bad, missing):
                    self.invoke(command, [flags[0], str(path), flags[1], str(root / 'other.csv')],
                                1, 'FAIL: invalid comparison input')


if __name__ == '__main__':
    unittest.main()
