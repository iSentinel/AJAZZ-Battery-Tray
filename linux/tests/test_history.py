"""Tests for the battery history file."""

import tempfile
import unittest
from datetime import datetime
from pathlib import Path

from ajazz_linux.daemon import Reading
from ajazz_linux.history import BatteryHistory

MOMENT = datetime(2026, 12, 13, 22, 40, 0)


class HistoryTests(unittest.TestCase):
    """Only changes of a fresh charge are written."""

    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.path = Path(self.folder.name) / "sub" / "history.csv"
        self.history = BatteryHistory(self.path)

    def tearDown(self):
        self.folder.cleanup()

    def test_changes_only(self):
        rounds = ([Reading("dock", 90)], [Reading("dock", 90)],
                  [Reading("dock", None, last_known=90)],
                  [Reading("dock", 89), Reading("BT", 100)])
        written = [self.history.record(item, MOMENT) for item in rounds]
        self.assertEqual(written, [1, 0, 0, 2])
        self.assertEqual(self.path.read_text().splitlines(), [
            "time,device,percent",
            "2026-12-13 22:40:00,dock,90",
            "2026-12-13 22:40:00,dock,89",
            "2026-12-13 22:40:00,BT,100",
        ])

    def test_write_error_is_not_raised(self):
        self.path.parent.mkdir(parents=True)
        self.path.mkdir()  # a folder where the file should be
        self.assertEqual(self.history.record([Reading("dock", 50)]), 0)


if __name__ == "__main__":
    unittest.main()
