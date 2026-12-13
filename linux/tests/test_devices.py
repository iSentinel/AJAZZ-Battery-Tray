"""Tests for dock discovery, Bluetooth parsing, scheduling and the CLI."""

import io
import json
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

from ajazz_linux import bluetooth, cli, hidraw
from ajazz_linux.daemon import ClockSchedule, Reading

# Real descriptor of the AJ159 dock command interface (interface 2).
VENDOR_DESCRIPTOR = bytes.fromhex("06ffff0902a10109021580257f95407508b102c0")
KEYBOARD_DESCRIPTOR = bytes.fromhex("05010906A101")


def make_hidraw(root: Path, name: str, usb_interface: str,
                hid_id: str, descriptor: bytes) -> None:
    """Create a fake /sys/class/hidraw/<name> entry like the kernel does."""
    real = root / "devices" / f"1-2:1.{usb_interface}" / f"{name}-hid"
    real.mkdir(parents=True)
    (real / "uevent").write_text(f"DRIVER=hid-generic\nHID_ID={hid_id}\n")
    (real / "report_descriptor").write_bytes(descriptor)
    entry = root / "class" / name
    entry.mkdir(parents=True)
    (entry / "device").symlink_to(real)


class DiscoveryTests(unittest.TestCase):
    """find_docks() picks only the dock command interface."""

    def test_only_matching_interface_is_found(self):
        dock_id = "0003:00003151:00005007"
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            make_hidraw(root, "hidraw0", "0", dock_id, KEYBOARD_DESCRIPTOR)
            make_hidraw(root, "hidraw1", "2", dock_id, VENDOR_DESCRIPTOR)
            make_hidraw(root, "hidraw2", "2", "0003:0000046D:0000C52B",
                        VENDOR_DESCRIPTOR)
            make_hidraw(root, "hidraw3", "2", dock_id, KEYBOARD_DESCRIPTOR)
            found = hidraw.find_docks(root / "class")
        self.assertEqual([d.node for d in found], [Path("/dev/hidraw1")])

    def test_mouse_on_cable_is_found(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            make_hidraw(root, "hidraw6", "2", "0003:00003151:00004026",
                        VENDOR_DESCRIPTOR)
            found = hidraw.find_docks(root / "class")
        self.assertEqual([(d.node, d.product) for d in found],
                         [(Path("/dev/hidraw6"), 0x4026)])

    def test_ioctl_codes_match_kernel_header(self):
        # HIDIOCSFEATURE(65) and HIDIOCGFEATURE(65) from <linux/hidraw.h>.
        self.assertEqual(hidraw._ioctl_code(0x06, 65), 0xC0414806)
        self.assertEqual(hidraw._ioctl_code(0x07, 65), 0xC0414807)

    def test_unapproved_report_is_never_sent(self):
        channel = hidraw.FeatureChannel(Path("/nonexistent"))
        with self.assertRaises(PermissionError):
            channel.send(bytes(65))


class BluetoothTests(unittest.TestCase):
    """Parsing of busctl output for BlueZ devices."""

    def test_device_paths(self):
        tree = ("/\n/org\n/org/bluez\n/org/bluez/hci0\n"
                "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF\n"
                "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF/service000a\n")
        self.assertEqual(bluetooth.parse_device_paths(tree),
                         ["/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF"])

    def test_property_values(self):
        # Real output for the AJ159 APEX over Bluetooth (2026-12-13).
        text = ('{"type":"s","data":"AJ159 APEX"}\n'
                '{"type":"b","data":true}\n')
        self.assertEqual(bluetooth.parse_property_values(text),
                         ["AJ159 APEX", True])
        battery = '{"type":"y","data":100}\n'
        self.assertEqual(bluetooth.parse_property_values(battery), [100])


class ScheduleTests(unittest.TestCase):
    """Clock update timing."""

    def test_new_dock_then_interval_then_replug(self):
        schedule = ClockSchedule(interval=300)
        self.assertTrue(schedule.is_due("d", 1000))
        schedule.mark_done("d", 1000)
        self.assertFalse(schedule.is_due("d", 1100))
        self.assertTrue(schedule.is_due("d", 1300))
        self.assertTrue(schedule.is_due("d", 900))  # system clock went back
        schedule.forget_missing(set())
        self.assertTrue(schedule.is_due("d", 1100))


class CliTests(unittest.TestCase):
    """The help text is available for every command."""

    def test_help(self):
        for argv in (["--help"], ["daemon", "--help"], ["battery", "--help"]):
            with redirect_stdout(io.StringIO()) as out:
                with self.assertRaises(SystemExit) as stop:
                    cli.main(argv)
            self.assertEqual(stop.exception.code, 0)
            self.assertIn("usage: ajazz-linux", out.getvalue())

    def run_battery(self, *options: str) -> str:
        """Run ``battery`` with fake readings and return its output."""
        readings = [Reading("2.4 GHz /dev/hidraw3", None, "asleep", 99),
                    Reading("Bluetooth AJ159", 100, "BlueZ")]
        with mock.patch.object(cli.daemon, "poll_once",
                               return_value=readings):
            with redirect_stdout(io.StringIO()) as out:
                self.assertEqual(cli.main(["battery", *options]), 0)
        return out.getvalue()

    def test_battery_text(self):
        self.assertEqual(self.run_battery().splitlines(), [
            "2.4 GHz /dev/hidraw3: asleep, last 99% (asleep)",
            "Bluetooth AJ159: 100% (BlueZ)",
        ])

    def test_battery_json(self):
        data = json.loads(self.run_battery("--json"))
        self.assertEqual(data[0], {"label": "2.4 GHz /dev/hidraw3",
                                   "percent": None, "detail": "asleep",
                                   "last_known": 99})
        self.assertEqual(data[1]["percent"], 100)


if __name__ == "__main__":
    unittest.main()
