"""Tests for processor, memory and temperature readings."""

import tempfile
import unittest
from pathlib import Path

from ajazz_linux import screen, system_stats


class SystemStatsTests(unittest.TestCase):
    """Values are read from fake kernel files."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        (self.root / "stat").write_text("cpu 100 0 100 600 200 0 0 0\n")
        (self.root / "meminfo").write_text(
            "MemTotal: 1000 kB\nMemFree: 100 kB\nMemAvailable: 600 kB\n")
        for zone, milli in (("0", "41000"), ("1", "55500")):
            path = self.root / f"thermal_zone{zone}"
            path.mkdir()
            (path / "temp").write_text(milli)

    def test_memory(self):
        self.assertEqual(system_stats.memory_percent(self.root), 40)

    def test_highest_temperature(self):
        self.assertEqual(system_stats.temperature(self.root), 55)
        self.assertIsNone(system_stats.temperature(self.root / "none"))

    def test_text_fits_the_screen(self):
        text = system_stats.stats_text(self.root, self.root, pause=0)
        self.assertEqual(text, "CPU   0%\nRAM  40%\nTEMP 55°")
        width, height, _ = screen.render_text(text, 2, "FFFFFF", "000000")
        self.assertLessEqual(max(width, height), 128)


if __name__ == "__main__":
    unittest.main()
