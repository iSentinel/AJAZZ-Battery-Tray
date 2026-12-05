"""Offline regression tests for the Apple startup measurement helper."""
import contextlib
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import MagicMock, patch

import measure_apple_worker as worker


class AppleWorkerTests(unittest.TestCase):
    """Use mocked subprocess responses; no actual device or app required."""

    def test_nearest_rank(self) -> None:
        """Use the nearest-rank definition for the 95th percentile."""
        self.assertEqual(worker.quantile(list(range(1, 21)), .95), 19)

    @patch("measure_apple_worker.capture_sample")
    def test_fixed_sample(self, run: MagicMock) -> None:
        """Measure only the fixed synthetic subprocess response."""
        run.return_value = json.dumps(worker.EXPECTED).encode()
        elapsed, count = worker.measure(Path("/app"), 5)
        self.assertGreaterEqual(elapsed, 0)
        self.assertGreater(count, 0)
        run.assert_called_once_with(
            [str(Path("/app")), "--internal-poll-sample"],
            5,
        )

    @patch("measure_apple_worker.capture_sample")
    def test_reject_real_or_malformed_data(self, run: MagicMock) -> None:
        """Reject actual charge payloads and malformed worker JSON."""
        for payload in (b'{"percent":83}', b"invalid"):
            run.return_value = payload
            with self.assertRaises(ValueError):
                worker.measure(Path("/app"), 5)

    @patch("measure_apple_worker.capture_sample")
    def test_strict_response_and_extent(self, run: MagicMock) -> None:
        """Reject ambiguous or oversized returned JSON; keep the sample unchanged."""
        raw = json.dumps(worker.EXPECTED).encode()
        padded = raw + b' ' * (worker.MAX_RESPONSE - len(raw))
        for valid in (raw, b'\xef\xbb\xbf' + raw, padded):
            run.return_value = valid
            self.assertEqual(worker.measure(Path('/app'), 5)[1], len(valid))
        for invalid in (padded + b' ', b'{"percent":83,' + raw[1:],
                        b'{"kind":NaN,' + raw[1:], b'[' * 65 + b']' * 65):
            run.return_value = invalid
            with self.assertRaises(ValueError):
                worker.measure(Path('/app'), 5)

    @patch("measure_apple_worker.capture_sample")
    def test_timeout(self, run: MagicMock) -> None:
        """Propagate the bounded subprocess timeout to the caller."""
        run.side_effect = subprocess.TimeoutExpired(["app"], 5)
        with self.assertRaises(subprocess.TimeoutExpired):
            worker.measure(Path("/app"), 5)

    def test_real_bounded_capture(self) -> None:
        """Use real inert children and refuse overflow before their deadline."""
        command = [sys.executable, '-c']
        valid = 'import sys; assert not sys.stdin.buffer.read(); sys.stdout.buffer.write(b"x"*4096)'
        self.assertEqual(worker.capture_sample([*command, valid], 5), b'x' * 4096)
        for body in ('sys.stdout.buffer.write(b"x"*4097); sys.stdout.flush()',
                     'sys.stderr.write("x"); sys.stderr.flush()'):
            code = 'import sys,time; ' + body + '; time.sleep(30)'
            with self.assertRaises(ValueError):
                worker.capture_sample([*command, code], 5)
        with self.assertRaises(subprocess.CalledProcessError):
            worker.capture_sample([*command, 'raise SystemExit(7)'], 5)

    def test_real_timeout_reaps_child(self) -> None:
        """Check the direct child is killed, waited and its pipes closed."""
        command = [sys.executable, '-c', 'import time; time.sleep(30)']
        original = subprocess.Popen
        children = []

        def track(*args: object, **kwargs: object) -> subprocess.Popen:
            """Observe only the synthetic subprocess created by this test."""
            process = original(*args, **kwargs)
            children.append(process)
            return process

        with patch('measure_apple_worker.subprocess.Popen', side_effect=track):
            with self.assertRaises(subprocess.TimeoutExpired):
                worker.capture_sample(command, 0.2)
        self.assertEqual(len(children), 1)
        self.assertIsNotNone(children[0].returncode)
        self.assertTrue(children[0].stdout.closed)
        self.assertTrue(children[0].stderr.closed)

    @patch("measure_apple_worker.measure", return_value=(10.5, 60))
    def test_csv_and_no_overwrite(self, measure: MagicMock) -> None:
        """Write five samples without replacing an existing export."""
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "worker.csv"
            self.assertEqual(worker.collect(Path("/app"), output, 5, 5),
                             [10.5] * 5)
            before = output.read_bytes()
            self.assertEqual(len(before.splitlines()), 6)
            with self.assertRaises(FileExistsError):
                worker.collect(Path("/app"), output, 5, 5)
            self.assertEqual(output.read_bytes(), before)
            self.assertEqual(measure.call_count, 5)

    @patch("measure_apple_worker.measure")
    def test_dry_run(self, measure: MagicMock) -> None:
        """Validate the plan without launching a worker or creating output."""
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "worker.csv"
            with contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(worker.main([
                    "--dry-run", "--output", str(output),
                ]), 0)
            self.assertFalse(output.exists())
            measure.assert_not_called()


if __name__ == "__main__":
    unittest.main()
