"""Qualify actual PE review CLI refusal paths without executing any binaries."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
import zipfile

from test_inventory_dotnet_host_headers import fixture

TOOLS = Path(__file__).resolve().parent
COMMANDS = ('inventory_dotnet_host_headers', 'verify_dotnet_header_reconstruction',
            'verify_dotnet_host_resources', 'verify_dotnet_host_sections',
            'verify_dotnet_resource_serialization')


class DotnetPeCliContracts(unittest.TestCase):
    """Exercise the shared pinned package boundary in real local processes."""

    def reject(self, command: str, exe: Path, package: Path, output: Path) -> None:
        """Require a bounded, noninteractive, redacted failure with exit two."""
        result = subprocess.run(
            [sys.executable, str(TOOLS / (command + '.py')),
             '--exe', str(exe), '--package', str(package), '--application', 'tray',
             '--output', str(output)], stdin=subprocess.DEVNULL,
            capture_output=True, text=True, encoding='utf-8', timeout=20, check=False)
        self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
        self.assertEqual(result.stdout, '')
        self.assertIn('ERROR:', result.stderr)
        self.assertNotIn('Traceback', result.stderr)
        self.assertNotIn('PRIVATE_CANARY', result.stderr)
        self.assertNotIn('PASS:', result.stderr)

    def inputs(self, root: Path) -> tuple[Path, Path]:
        """Make an inert PE header and correctly named but unpinned host ZIP."""
        exe, pack = root / 'fixture.exe', root / 'fixture.nupkg'
        exe.write_bytes(fixture(2))
        with zipfile.ZipFile(pack, 'w') as archive:
            archive.writestr('runtimes/win-x64/native/singlefilehost.exe', fixture())
        return exe, pack

    def test_unpinned_host_rejected(self) -> None:
        """The correct member name cannot substitute for the pinned host bytes."""
        with tempfile.TemporaryDirectory(prefix='PRIVATE_CANARY-') as directory:
            root = Path(directory)
            exe, pack = self.inputs(root)
            for command in COMMANDS:
                with self.subTest(command=command):
                    output = root / (command + '.json')
                    self.reject(command, exe, pack, output)
                    self.assertFalse(output.exists())

    def test_missing_inputs_and_existing_report(self) -> None:
        """Missing input must not create evidence or replace an existing report."""
        with tempfile.TemporaryDirectory(prefix='PRIVATE_CANARY-') as directory:
            root = Path(directory)
            exe, pack = self.inputs(root)
            missing = root / 'missing'
            sentinel = b'previous local review\n'
            for command in COMMANDS:
                with self.subTest(command=command):
                    output = root / (command + '.json')
                    self.reject(command, missing, pack, output)
                    self.assertFalse(output.exists())
                    self.reject(command, exe, missing, output)
                    self.assertFalse(output.exists())
                    output.write_bytes(sentinel)
                    self.reject(command, exe, pack, output)
                    self.assertEqual(output.read_bytes(), sentinel)


if __name__ == '__main__':
    unittest.main()
