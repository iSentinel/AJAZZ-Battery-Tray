"""Qualify bounded QA output and metadata without running a real lab."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from bounded_subprocess import capture
from run_offline_qa import MAX_EVIDENCE, ROOT, compiler_version, git_value, run_step


class BoundedQaOutputTests(unittest.TestCase):
    """Retain evidence and exit codes without buffering excess output."""

    def test_capture_discard_and_nonzero(self) -> None:
        """Discard stderr and preserve bounded stdout for nonzero exits."""
        command = [sys.executable, '-c', 'import sys; print("abc"); '
                   'sys.stderr.write("x"*100000); raise SystemExit(7)']
        with self.assertRaises(subprocess.CalledProcessError) as result:
            capture(command, 5, 16, discard_stderr=True)
        self.assertEqual(result.exception.returncode, 7)
        self.assertEqual(result.exception.output.strip(), b'abc')
        with self.assertRaises(ValueError):
            capture(command, 5, 16, merge_stderr=True, discard_stderr=True)

    def test_qa_output_and_exit_contract(self) -> None:
        """Retain exact bounded bytes on success and ordinary failure."""
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for code in (0, 7):
                path = root / str(code)
                body = ('import sys; assert not sys.stdin.buffer.read(); '
                        'sys.stdout.buffer.write(b"x"*8); '
                        f'sys.stderr.write("private"); raise SystemExit({code})')
                with patch('run_offline_qa.MAX_EVIDENCE', 8):
                    result = run_step(['-c', body], 5, path)
                self.assertEqual(result['status'], 'PASS' if code == 0 else 'FAIL')
                self.assertEqual(result['exit_code'], code)
                self.assertEqual(path.read_bytes(), b'x' * 8)
                self.assertEqual(run_step(['-c', body], 5, path)['status'], 'ERROR')
                self.assertEqual(path.read_bytes(), b'x' * 8)

    def test_qa_overflow_and_timeout(self) -> None:
        """Never publish truncated output as valid audit evidence."""
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            body = 'import sys,time; sys.stdout.buffer.write(b"x"*9); sys.stdout.flush(); time.sleep(30)'
            with patch('run_offline_qa.MAX_EVIDENCE', 8):
                result = run_step(['-c', body], 5, root / 'overflow')
            self.assertEqual((result['status'], result['exit_code']), ('ERROR', None))
            self.assertEqual((root / 'overflow').read_bytes(), b'')
            result = run_step(['-c', 'import time; time.sleep(30)'], 1, root / 'timeout')
            self.assertEqual((result['status'], result['exit_code']), ('TIMEOUT', None))
            self.assertEqual((root / 'timeout').read_bytes(), b'')
            self.assertEqual(run_step(['-c', 'raise SystemExit(4)'], 5)['exit_code'], 4)

    def test_metadata_limits(self) -> None:
        """Bound Git and compiler metadata and fail closed on invalid output."""
        with patch('run_offline_qa.capture', return_value=b'a\n') as run:
            self.assertEqual(git_value('rev-parse', 'HEAD'), 'a')
            run.assert_called_once_with(['git', 'rev-parse', 'HEAD'], 10,
                                        MAX_EVIDENCE, cwd=ROOT, discard_stderr=True)
            run.reset_mock()
            run.return_value = b'x' * 300 + b'\nother'
            self.assertEqual(compiler_version(), 'x' * 256)
            run.assert_called_once_with(['cc', '--version'], 10, 65536, discard_stderr=True)
            run.side_effect = ValueError('overflow')
            self.assertEqual(compiler_version(), 'unavailable')
            with self.assertRaises(ValueError):
                git_value('status', '--porcelain')


if __name__ == '__main__':
    unittest.main()
