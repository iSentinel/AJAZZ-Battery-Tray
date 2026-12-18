"""Tests for the device lock shared by threads and separate programs.

A plain temporary file stands in for ``/dev/hidrawN``, and a second
Python process plays "another program" (for example the daemon while
the window changes a setting). It runs with a different session
folder (``XDG_RUNTIME_DIR``) and no session at all, like a CLI over
SSH next to the desktop tray. No real device is used.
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
    """Gives every test its own fake device file."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.node = self.folder / "hidraw7"
        self.node.write_bytes(b"")

    def start_other_program(self, runtime_dir: str | None = "other",
                            node: Path | None = None) -> subprocess.Popen:
        """Start a second process that holds the lock until stopped.

        Args:
            runtime_dir: Session folder name for the other process, or
                ``None`` for no session folder at all (as over SSH).
            node: Path the other process uses for the same device.
        """
        environment = {key: value for key, value in os.environ.items()
                       if key != "XDG_RUNTIME_DIR"}
        if runtime_dir is not None:
            environment["XDG_RUNTIME_DIR"] = str(self.folder / runtime_dir)
        environment["PYTHONPATH"] = str(LINUX_FOLDER)
        other = subprocess.Popen(
            [sys.executable, "-c", HOLDER_SCRIPT, str(node or self.node)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
            env=environment)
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

    def test_different_sessions_share_the_lock(self):
        for runtime_dir in ("desktop-session", None):
            with self.subTest(runtime_dir=runtime_dir):
                other = self.start_other_program(runtime_dir)
                with self.assertRaises(device_lock.DeviceBusy):
                    with device_lock.transaction(self.node, wait=0.2):
                        pass
                other.stdin.write("done\n")
                other.stdin.flush()
                other.wait(10)

    def test_other_spelling_of_the_path_shares_the_lock(self):
        link = self.folder / "by-name"
        link.symlink_to(self.node)
        self.start_other_program(node=link)
        with self.assertRaises(device_lock.DeviceBusy):
            with device_lock.transaction(self.node, wait=0.2):
                pass

    def test_feature_channel_waits_for_a_busy_device(self):
        self.start_other_program()
        with mock.patch.object(device_lock, "DEFAULT_WAIT", 0.2):
            with self.assertRaises(device_lock.DeviceBusy):
                with hidraw.FeatureChannel(self.node):
                    pass

    def test_unplugged_device_is_an_error_not_a_hang(self):
        with self.assertRaises(FileNotFoundError):
            with device_lock.transaction(self.folder / "hidraw9", wait=0):
                pass

    def test_setting_change_sends_nothing_while_busy(self):
        self.start_other_program()
        device = hidraw.HidrawDevice(self.node, 2, 0x4026)
        with mock.patch.object(device_lock, "DEFAULT_WAIT", 0.2), \
                mock.patch.object(mouse_settings,
                                  "_send_write") as send_write:
            self.assertFalse(mouse_settings.set_rate(device, 500))
        send_write.assert_not_called()


class ReplacedDeviceTests(LockTestCase):
    """Messages never go to a device other than the locked one."""

    def replace_node(self):
        """Put a new file under the same name (like unplug and replug)."""
        newcomer = self.folder / "newcomer"
        newcomer.write_bytes(b"")
        newcomer.replace(self.node)

    def test_nested_transaction_refuses_a_replaced_device(self):
        with device_lock.transaction(self.node):
            self.replace_node()
            with self.assertRaises(device_lock.DeviceReplaced):
                with device_lock.transaction(self.node):
                    pass

    def test_channel_uses_the_locked_file(self):
        with device_lock.transaction(self.node) as locked:
            with hidraw.FeatureChannel(self.node) as channel:
                self.assertEqual(channel._fd, locked)

    def test_channel_refuses_a_replaced_device(self):
        with device_lock.transaction(self.node):
            self.replace_node()
            with self.assertRaises(device_lock.DeviceReplaced):
                with hidraw.FeatureChannel(self.node):
                    pass

    def test_replaced_while_waiting_closes_the_file(self):
        opened = []
        real_open = os.open

        def remember_open(*args, **kwargs):
            opened.append(real_open(*args, **kwargs))
            return opened[-1]

        with mock.patch.object(device_lock.os, "open", remember_open), \
                mock.patch.object(device_lock, "_wait_for_flock",
                                  side_effect=lambda *_: self.replace_node()):
            with self.assertRaises(device_lock.DeviceReplaced):
                with device_lock.transaction(self.node):
                    pass
        with self.assertRaises(OSError):
            os.fstat(opened[0])  # already closed

    def test_unexpected_lock_error_closes_the_file(self):
        opened = []
        real_open = os.open

        def remember_open(*args, **kwargs):
            opened.append(real_open(*args, **kwargs))
            return opened[-1]

        with mock.patch.object(device_lock.os, "open", remember_open), \
                mock.patch.object(device_lock.fcntl, "flock",
                                  side_effect=OSError(5, "I/O error")):
            with self.assertRaises(OSError):
                with device_lock.transaction(self.node):
                    pass
        with self.assertRaises(OSError):
            os.fstat(opened[0])  # already closed


class EndpointCheckTests(LockTestCase):
    """The open file is asked which device it is before sending."""

    def test_ioctl_codes_match_kernel_header(self):
        read = hidraw._IOC_READ
        self.assertEqual(hidraw._ioctl_code(0x01, 4, read), 0x80044801)
        self.assertEqual(hidraw._ioctl_code(0x02, 4100, read), 0x90044802)
        self.assertEqual(hidraw._ioctl_code(0x03, 8, read), 0x80084803)

    def check(self, ids, descriptor):
        """Run check_endpoint with a fake device answer."""
        with mock.patch.object(hidraw, "_device_ids", return_value=ids), \
                mock.patch.object(hidraw, "_descriptor",
                                  return_value=descriptor):
            hidraw.check_endpoint(0, 0x5007)

    def test_expected_dock_interface_passes(self):
        self.check((0x3151, 0x5007), hidraw.VENDOR_USAGE_BYTES)

    def test_other_device_is_refused(self):
        with self.assertRaises(PermissionError):
            self.check((0x046D, 0xC52B), hidraw.VENDOR_USAGE_BYTES)

    def test_other_interface_is_refused(self):
        with self.assertRaises(PermissionError):
            self.check((0x3151, 0x5007), bytes.fromhex("05010906A101"))

    def test_file_that_is_no_hid_device_is_refused(self):
        with self.assertRaises(OSError):
            with hidraw.FeatureChannel(self.node, 0x5007):
                pass


if __name__ == "__main__":
    unittest.main()
