"""Tests for the device lock shared by threads and separate programs.

A plain temporary file stands in for ``/dev/hidrawN``, and a second
Python process plays "another program" (for example the daemon while
the window changes a setting). No real device is used.
"""

import os
import subprocess
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

from ajazz_linux import device_lock, hidraw, mouse_settings

LINUX_FOLDER = Path(__file__).resolve().parents[1]

# Second program: takes the lock, says "held", waits for one input line.
HOLDER_SCRIPT = """
import sys
from pathlib import Path
from ajazz_linux import device_lock
with device_lock.transaction(Path(sys.argv[1])):
    print("held", flush=True)
    sys.stdin.readline()
"""


class LockTestCase(unittest.TestCase):
    """Gives every test its own runtime folder and fake device file."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.node = self.folder / "hidraw7"
        self.node.write_bytes(b"")
        environment = mock.patch.dict(
            os.environ, {"XDG_RUNTIME_DIR": str(self.folder)})
        environment.start()
        self.addCleanup(environment.stop)

    def start_other_program(self) -> subprocess.Popen:
        """Start a second process that holds the lock until stopped."""
        other = subprocess.Popen(
            [sys.executable, "-c", HOLDER_SCRIPT, str(self.node)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
            env={**os.environ, "PYTHONPATH": str(LINUX_FOLDER)})
        self.addCleanup(other.wait, 10)
        self.addCleanup(other.stdout.close)
        self.addCleanup(other.stdin.close)
        self.assertEqual(other.stdout.readline().strip(), "held")
        return other


class SameProgramTests(LockTestCase):
    """Nested use in one thread works; other threads wait."""

    def test_nested_transactions_in_one_thread(self):
        with device_lock.transaction(self.node):
            with device_lock.transaction(self.node, wait=0):
                pass
        with device_lock.transaction(self.node, wait=0):
            pass  # free again after the outer block ended

    def test_other_thread_is_kept_out(self):
        errors = []

        def try_it():
            try:
                with device_lock.transaction(self.node, wait=0.1):
                    pass
            except device_lock.DeviceBusy as error:
                errors.append(error)

        with device_lock.transaction(self.node):
            worker = threading.Thread(target=try_it)
            worker.start()
            worker.join()
        self.assertEqual(len(errors), 1)


class TwoProgramsTests(LockTestCase):
    """A second process keeps this one away from the device."""

    def test_busy_while_other_program_holds_it(self):
        other = self.start_other_program()
        with self.assertRaises(device_lock.DeviceBusy):
            with device_lock.transaction(self.node, wait=0.2):
                pass
        other.stdin.write("done\n")
        other.stdin.flush()
        other.wait(10)
        with device_lock.transaction(self.node, wait=2):
            pass  # free once the other program has finished

    def test_feature_channel_does_not_open_a_busy_device(self):
        self.start_other_program()
        # Same device name, but the file does not exist: if the channel
        # tried to open it, the error would be FileNotFoundError.
        missing = self.folder / "unplugged" / self.node.name
        with mock.patch.object(device_lock, "DEFAULT_WAIT", 0.2):
            with self.assertRaises(device_lock.DeviceBusy):
                with hidraw.FeatureChannel(missing):
                    pass

    def test_setting_change_sends_nothing_while_busy(self):
        self.start_other_program()
        device = hidraw.HidrawDevice(self.node, 2, 0x4026)
        with mock.patch.object(device_lock, "DEFAULT_WAIT", 0.2), \
                mock.patch.object(mouse_settings,
                                  "_send_write") as send_write:
            self.assertFalse(mouse_settings.set_rate(device, 500))
        send_write.assert_not_called()


if __name__ == "__main__":
    unittest.main()
