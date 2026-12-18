"""Tests for the time-left guess and history reading."""

import tempfile
import unittest
from datetime import datetime, timedelta
from pathlib import Path

from ajazz_linux.battery_stats import (Point, last_week, read_history,
                                       time_left)

START = datetime(2026, 12, 1, 8, 0, 0)
MOUSE = "2.4 GHz /dev/hidraw3"


def points(*pairs):
    """Build points from (hours after START, percent) pairs."""
    return [Point(START + timedelta(hours=hours), MOUSE, percent)
            for hours, percent in pairs]


class TimeLeftTests(unittest.TestCase):
    """The guess uses only the drop since the last charging."""

    def test_steady_drop(self):
        # 10% in 5 hours, 50% left -> 25 hours.
        self.assertAlmostEqual(time_left(points((0, 60), (5, 50)), MOUSE),
                               25.0)

    def test_charging_starts_a_new_run(self):
        history = points((0, 90), (10, 20), (11, 100), (13, 96))
        # Only 100 -> 96 in 2 hours counts: 96 / 2 per hour = 48 hours.
        self.assertAlmostEqual(time_left(history, MOUSE), 48.0)

    def test_too_little_data(self):
        self.assertIsNone(time_left(points((0, 80)), MOUSE))
        self.assertIsNone(time_left(points((0, 80), (0.1, 70)), MOUSE))
        self.assertIsNone(time_left(points((0, 80), (5, 79)), MOUSE))
        self.assertIsNone(time_left(points((0, 80), (5, 70)), "other"))

    def test_last_week(self):
        history = points((0, 80), (24 * 8, 70))
        now = START + timedelta(days=8, hours=1)
        self.assertEqual(last_week(history, now), history[1:])


class ReadHistoryTests(unittest.TestCase):
    """The CSV file written by :mod:`history`."""

    def test_reads_and_skips_broken_lines(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "history.csv"
            path.write_text("time,device,percent\n"
                            f"2026-12-01 08:00:00,{MOUSE},80\n"
                            "broken line\n")
            self.assertEqual(read_history(path), points((0, 80)))
            self.assertEqual(read_history(Path(folder) / "none.csv"), [])


if __name__ == "__main__":
    unittest.main()
