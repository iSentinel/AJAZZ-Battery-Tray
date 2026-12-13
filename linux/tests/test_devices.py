"""Tests for dock discovery, Bluetooth parsing, scheduling and the CLI."""

import io
import json
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

from ajazz_linux import bluetooth, cli, hidraw
from ajazz_linux.daemon import ClockSchedule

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

    def test_ioctl_codes_match_kernel_header(self):
        # HIDIOCSFEATURE(65) and HIDIOCGFEATURE(65) from <linux/hidraw.h>.
        self.assertEqual(hidraw._ioctl_code(0x06, 65), 0xC0414806)
        self.assertEqual(hidraw._ioctl_code(0x07, 65), 0xC0414807)

    def test_unapproved_report_is_never_sent(self):
        channel = hidraw.FeatureChannel(Path("/nonexistent"))
        with self.assertRaises(PermissionError):
            channel.send(bytes(65))


class BluetoothTests(unittest.TestCase):
    """Parsing of BlueZ object list returned by busctl."""

    def test_connected_devices_with_battery(self):
        def prop(value):
            return {"type": "v", "data": value}
        objects = {
            "/org/bluez/hci0/dev_A": {
                "org.bluez.Device1": {"Alias": prop("AJ159 APEX"),
                                      "Connected": prop(True)},
                "org.bluez.Battery1": {"Percentage": prop(64)},
            },
            "/org/bluez/hci0/dev_B": {
                "org.bluez.Device1": {"Alias": prop("Headset"),
                                      "Connected": prop(False)},
                "org.bluez.Battery1": {"Percentage": prop(20)},
            },
            "/org/bluez/hci0": {"org.bluez.Adapter1": {}},
        }
        text = json.dumps({"type": "a{oa{sa{sv}}}", "data": [objects]})
        self.assertEqual(bluetooth.parse_managed_objects(text),
                         [bluetooth.BluetoothBattery("AJ159 APEX", 64)])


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


if __name__ == "__main__":
    unittest.main()
