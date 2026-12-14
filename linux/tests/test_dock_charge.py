"""Tests for showing a low charge on the dock screen."""

import unittest
from pathlib import Path
from unittest import mock

from ajazz_linux import dock_charge, screen
from ajazz_linux.daemon import Reading
from ajazz_linux.hidraw import HidrawDevice

DOCK = HidrawDevice(Path("/dev/hidraw3"), 2)


def dock_reading(percent: int | None) -> list[Reading]:
    """One reading taken through the 2.4 GHz dock."""
    return [Reading("2.4 GHz /dev/hidraw3", percent, dock=DOCK)]


class ChargeMessagesTests(unittest.TestCase):
    """The picture is centered and always the same size."""

    def test_same_rectangle_for_one_and_two_digits(self):
        for percent in (9, 25):
            header = dock_charge.charge_messages(percent)[0]
            self.assertEqual(header[9:13], bytes((30, 50, 98, 78)))

    def test_red_at_ten_percent(self):
        red = screen.rgb565(dock_charge.RED)
        yellow = screen.rgb565(dock_charge.YELLOW)
        low = b"".join(dock_charge.charge_messages(10)[1:])
        warn = b"".join(dock_charge.charge_messages(11)[1:])
        self.assertIn(red, low)
        self.assertNotIn(yellow, low)
        self.assertIn(yellow, warn)


class ChargeDisplayTests(unittest.TestCase):
    """When the dock screen is changed."""

    def setUp(self):
        self.show = self._patch("show")
        self.show_clock = self._patch("show_clock")
        self.display = dock_charge.ChargeDisplay()

    def _patch(self, name):
        """Replace one ``screen`` function with a fake that succeeds."""
        patcher = mock.patch.object(screen, name, return_value=True)
        self.addCleanup(patcher.stop)
        return patcher.start()

    def run_rounds(self, *percents):
        """Feed one reading per round."""
        for percent in percents:
            self.display.update(dock_reading(percent))

    def test_nothing_above_threshold(self):
        self.run_rounds(100, 50, 26)
        self.show.assert_not_called()

    def test_sent_once_per_number(self):
        self.run_rounds(25, 25, 24, None, 24)
        self.assertEqual(self.show.call_count, 2)

    def test_clock_back_after_charging(self):
        self.run_rounds(20, 40, 60)
        self.assertEqual(self.show.call_count, 1)
        self.show_clock.assert_called_once_with(DOCK)

    def test_cable_and_bluetooth_are_ignored(self):
        self.display.update([Reading("Bluetooth AJ159", 5, "BlueZ")])
        self.show.assert_not_called()

    def test_failed_upload_is_retried(self):
        self.show.return_value = False
        self.run_rounds(20, 20)
        self.assertEqual(self.show.call_count, 2)


if __name__ == "__main__":
    unittest.main()
