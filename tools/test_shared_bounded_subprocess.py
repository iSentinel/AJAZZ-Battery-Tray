"""Qualify shared bounded capture with inert children and mocked consumers."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from types import ModuleType
from unittest.mock import patch

from bounded_subprocess import capture
from build_local_inno674_candidate import COMPILER_OUTPUT_LIMIT, arguments, compiler_output
from observe_native_package_selftests import run_case


class SharedCaptureTests(unittest.TestCase):
    """Preserve output, deadline and noninteractive execution contracts."""

    def test_merged_output_and_cwd(self) -> None:
        """Bound combined streams and preserve an explicit working directory."""
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / 'fixture').write_bytes(b'abc')
            code = ('import sys; assert not sys.stdin.buffer.read(); '
                    'sys.stdout.buffer.write(open("fixture","rb").read()); '
                    'sys.stdout.flush(); sys.stderr.write("def")')
            self.assertEqual(capture([sys.executable, '-c', code], 5, 6,
                                     cwd=root, merge_stderr=True), b'abcdef')
            with self.assertRaises(ValueError):
                capture([sys.executable, '-c', code], 5, 5, cwd=root, merge_stderr=True)

    def test_compiler_banner(self) -> None:
        """Require exactly one pinned version banner in bounded merged output."""
        root = Path('synthetic')
        banner = b'Compiler engine version: Inno Setup 6.7.4\n'
        with patch('build_local_inno674_candidate.capture', return_value=banner) as run:
            compiler_output(root, root, root, root)
            run.assert_called_once_with(arguments(root, root, root, root), 300,
                                        COMPILER_OUTPUT_LIMIT, cwd=root, merge_stderr=True)
            for raw in (b'', banner * 2, banner.replace(b'6.7.4', b'6.7.1')):
                run.return_value = raw
                with self.assertRaises(ValueError):
                    compiler_output(root, root, root, root)

    def test_darwin_directory(self) -> None:
        """Reject invalid paths without touching the actual lease or launching HID."""
        with patch.dict(sys.modules, {"fcntl": ModuleType("fcntl")}):
            import check_apple_io_lease as lease
            absolute = str(Path.cwd())
            with patch.object(lease, 'capture', return_value=(absolute + '\n').encode()) as run:
                self.assertEqual(lease.temp_directory(), absolute)
                run.assert_called_once_with(['getconf', 'DARWIN_USER_TEMP_DIR'], 5, 4096)
                for raw in (b'', b'relative', (absolute + '\nother').encode(),
                            (absolute + '\x00other').encode()):
                    run.return_value = raw
                    with self.assertRaises(RuntimeError):
                        lease.temp_directory()

    def test_selftest_closed_stdin(self) -> None:
        """Ensure fixed native modes use closed stdin and discarded output."""
        with patch('observe_native_package_selftests.subprocess.run') as run:
            run.return_value = subprocess.CompletedProcess([], 0)
            result = run_case(Path('synthetic'), ('--help', 0, 5), {})
            self.assertEqual(result['result'], 'PASS')
            for key in ('stdin', 'stdout', 'stderr'):
                self.assertEqual(run.call_args.kwargs[key], subprocess.DEVNULL)
            self.assertEqual(run.call_args.kwargs['timeout'], 15)


if __name__ == '__main__':
    unittest.main()
