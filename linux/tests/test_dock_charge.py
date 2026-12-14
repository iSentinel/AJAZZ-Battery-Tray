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

    def test_red_below_ten_percent(self):
        red = screen.rgb565(dock_charge.RED)
        yellow = screen.rgb565(dock_charge.YELLOW)
        low = b"".join(dock_charge.charge_messages(9)[1:])
        warn = b"".join(dock_charge.charge_messages(10)[1:])
        self.assertIn(red, low)
        self.assertNotIn(yellow, low)
        self.assertIn(yellow, warn)


class ChargeDisplayTests(unittest.TestCase):
    """When the dock screen is changed."""

    def setUp(self):
        self.show = self._patch("show")
        self.show_clock = self._patch("show_clock")
        self.now = 0.0
        self.display = dock_charge.ChargeDisplay(clock=lambda: self.now)

    def _patch(self, name):
        """Replace one ``screen`` function with a fake that succeeds."""
        patcher = mock.patch.object(screen, name, return_value=True)
        self.addCleanup(patcher.stop)
        return patcher.start()

    def run_rounds(self, *percents, step=60.0):
        """Feed one reading per round, ``step`` seconds apart."""
        for percent in percents:
            self.display.update(dock_reading(percent))
            self.now += step

    def test_nothing_above_threshold(self):
        self.run_rounds(100, 50, 26)
        self.show.assert_not_called()
        self.show_clock.assert_not_called()

    def test_below_ten_stays_and_follows_the_number(self):
        self.run_rounds(9, 9, 9, 8, 8, step=600)
        self.assertEqual(self.show.call_count, 2)
        self.show_clock.assert_not_called()

    def test_low_range_shows_a_minute_every_ten_minutes(self):
        # Rounds every minute for 21 minutes at a steady 20%.
        self.run_rounds(*[20] * 21)
        self.assertEqual(self.show.call_count, 3)  # minutes 0, 10, 20
        self.assertEqual(self.show_clock.call_count, 2)  # minutes 1, 11

    def test_clock_back_after_charging(self):
        self.run_rounds(5, 40, 60)
        self.assertEqual(self.show.call_count, 1)
        self.show_clock.assert_called_once_with(DOCK)

    def test_shown_at_once_after_charging_and_new_drop(self):
        self.run_rounds(20, 40, 25)
        self.assertEqual(self.show.call_count, 2)

    def test_asleep_mouse_changes_nothing(self):
        self.run_rounds(5, None, None)
        self.assertEqual(self.show.call_count, 1)
        self.show_clock.assert_not_called()

    def test_cable_and_bluetooth_are_ignored(self):
        self.display.update([Reading("Bluetooth AJ159", 5, "BlueZ")])
        self.show.assert_not_called()

    def test_stop_brings_back_the_clock(self):
        self.run_rounds(5)
        self.display.stop()
        self.show_clock.assert_called_once_with(DOCK)

    def test_failed_upload_is_retried(self):
        self.show.return_value = False
        self.run_rounds(5, 5)
        self.assertEqual(self.show.call_count, 2)


if __name__ == "__main__":
    unittest.main()
