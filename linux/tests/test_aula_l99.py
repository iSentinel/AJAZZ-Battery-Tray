"""Tests for the AULA L99 battery reading through its 2.4 GHz dongle."""

import contextlib
import socket
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from ajazz_linux import aula_l99, config, daemon
from test_devices import KEYBOARD_DESCRIPTOR, make_hidraw

DONGLE_ID = "0003:000005AC:0000024F"
# Real descriptors of the owner's dongle, interfaces 3 and 4 (FF60:0061).
BATTERY_DESCRIPTOR = bytes.fromhex(
    "0660ff0961a101096215002600ff9520750881020963150026ff00952075089102c0")
WIDE_DESCRIPTOR = bytes.fromhex(
    "0660ff0961a101096215002600ff9540750881020963150026ff00954075089102c0")


def real_reply() -> bytes:
    """Answer captured on Linux on 2026-12-27: 94%."""
    reply = bytearray(32)
    reply[:4] = bytes([0x20, 0x01, 0x00, 0x5E])
    reply[31] = 0x7F
    return bytes(reply)


class MessageTests(unittest.TestCase):
    """The question and the answer."""

    def test_question_matches_the_approved_bytes(self):
        request = aula_l99.battery_request()
        self.assertEqual(len(request), 33)
        self.assertEqual(request[:3], bytes([0x00, 0x20, 0x01]))
        self.assertEqual(request[-1], 0x21)
        self.assertEqual(set(request[3:-1]), {0})

    def test_real_answer_gives_the_percent(self):
        self.assertEqual(aula_l99.decode_battery_reply(real_reply()), 94)
        self.assertEqual(
            aula_l99.decode_battery_reply(b"\x00" + real_reply()), 94)

    def test_other_reports_give_nothing(self):
        no_reading = bytes([0x20, 0x01, 0x00, 0x00]) + bytes(28)
        too_high = bytes([0x20, 0x01, 0x00, 101]) + bytes(28)
        other = bytes([0x05, 0x01, 0x00, 50]) + bytes(28)
        for report in (no_reading, too_high, other, real_reply()[:8]):
            self.assertIsNone(aula_l99.decode_battery_reply(report))

    def test_only_the_question_can_be_sent(self):
        with self.assertRaises(PermissionError):
            aula_l99._send(-1, bytes(33))


class DiscoveryTests(unittest.TestCase):
    """Only interface 3 of the dongle is used."""

    def test_only_the_battery_interface_is_found(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            make_hidraw(root, "hidraw1", "0", DONGLE_ID, KEYBOARD_DESCRIPTOR)
            make_hidraw(root, "hidraw4", "3", DONGLE_ID, BATTERY_DESCRIPTOR)
            make_hidraw(root, "hidraw5", "4", DONGLE_ID, WIDE_DESCRIPTOR)
            make_hidraw(root, "hidraw6", "3", "0003:00000C45:0000800A",
                        BATTERY_DESCRIPTOR)
            found = aula_l99.find_dongles(root / "class")
        self.assertEqual([(d.node, d.interface) for d in found],
                         [(Path("/dev/hidraw4"), 3)])


class ReadTests(unittest.TestCase):
    """read_battery() with a fake device file (a socket pair)."""

    def read_with(self, replies: list[bytes]):
        """Run read_battery() and return (result, bytes the device got)."""
        ours, device = socket.socketpair(socket.AF_UNIX,
                                         socket.SOCK_SEQPACKET)
        with ours, device:
            for reply in replies:
                device.send(reply)
            lock = contextlib.nullcontext(ours.fileno())
            with mock.patch.object(aula_l99.device_lock, "transaction",
                                   return_value=lock), \
                    mock.patch.object(aula_l99.hidraw, "check_endpoint"), \
                    mock.patch.object(aula_l99, "REPLY_TIMEOUT", 0.05):
                result = aula_l99.read_battery(
                    aula_l99.hidraw.HidrawDevice(Path("/dev/hidraw4"), 3))
            return result, device.recv(64)

    def test_answer_after_other_traffic(self):
        other = bytes([0x05]) + bytes(31)
        result, sent = self.read_with([other, real_reply()])
        self.assertEqual(result.percent, 94)
        self.assertEqual(sent, aula_l99.battery_request())

    def test_sleeping_keyboard(self):
        result, _ = self.read_with([])
        self.assertIsNone(result.percent)
        self.assertIn("no answer", result.reason)

    def test_wrong_device_is_reported_not_raised(self):
        with mock.patch.object(aula_l99.device_lock, "transaction",
                               side_effect=PermissionError("not it")):
            result = aula_l99.read_battery(
                aula_l99.hidraw.HidrawDevice(Path("/dev/hidraw4"), 3))
        self.assertIsNone(result.percent)
        self.assertIn("not readable", result.reason)


class OptInTests(unittest.TestCase):
    """The keyboard is read only when the user turned it on."""

    def poll(self, enabled: bool) -> tuple[list, mock.Mock]:
        """Run poll_once() with no docks; return readings and the finder."""
        settings = daemon.DaemonSettings(sync_clock=False, aula_l99=enabled)
        dongle = aula_l99.hidraw.HidrawDevice(Path("/dev/hidraw4"), 3,
                                              aula_l99.DONGLE_PRODUCT_ID)
        answer = aula_l99.BatteryResult(94, "dongle")
        with mock.patch.object(daemon.hidraw, "find_docks", return_value=[]), \
                mock.patch.object(aula_l99, "find_dongles",
                                  return_value=[dongle]) as finder, \
                mock.patch.object(aula_l99, "read_battery",
                                  return_value=answer):
            return daemon.poll_once(settings, daemon.ClockSchedule(0)), finder

    def test_off_by_default(self):
        self.assertFalse(config.Settings().aula_l99)
        self.assertFalse(daemon.DaemonSettings().aula_l99)
        readings, finder = self.poll(False)
        self.assertEqual(readings, [])
        finder.assert_not_called()

    def test_on_adds_the_keyboard(self):
        readings, _ = self.poll(True)
        self.assertEqual([(r.label, r.percent) for r in readings],
                         [("AULA L99 /dev/hidraw4", 94)])


if __name__ == "__main__":
    unittest.main()
