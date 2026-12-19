"""Smoke tests for the application window (skipped without PyQt6)."""

import os
import tempfile
import unittest
from datetime import datetime, timedelta
from pathlib import Path
from unittest import mock

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

try:
    from PyQt6.QtWidgets import QApplication

    from ajazz_linux import app, app_battery, app_dock
except ImportError:  # PyQt6 is optional
    app = None

from ajazz_linux import battery_stats, i18n  # noqa: E402
from ajazz_linux.daemon import DaemonSettings, Reading  # noqa: E402

i18n.set_language("en")
MOUSE = "2.4 GHz /dev/hidraw3"


@unittest.skipIf(app is None, "PyQt6 is not installed")
class WindowTests(unittest.TestCase):
    """The window builds, shows values and draws the chart."""

    def setUp(self):
        self.qt = QApplication.instance() or QApplication([])
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        patcher = mock.patch.dict(os.environ, {
            "XDG_STATE_HOME": folder.name, "XDG_CONFIG_HOME": folder.name})
        patcher.start()
        self.addCleanup(patcher.stop)
        self.folder = Path(folder.name)

    def test_window_shows_values_and_chart(self):
        window = app.MainWindow(DaemonSettings())
        window.show_readings([Reading(MOUSE, 80)])
        self.assertIn(f"{MOUSE}: 80%", window.battery._values.text())
        self.assertFalse(window.grab().isNull())

    def test_time_left_in_text(self):
        now = datetime.now()
        points = [battery_stats.Point(now - timedelta(hours=10), MOUSE, 90),
                  battery_stats.Point(now, MOUSE, 80)]
        text = app_battery.describe_with_time_left(Reading(MOUSE, 80),
                                                   points)
        self.assertEqual(text, f"{MOUSE}: 80% (about 80 h left)")

    def test_settings_are_saved(self):
        window = app.MainWindow(DaemonSettings())
        window.battery._set_dock_charge(False)
        saved = (self.folder / "ajazz-linux" / "settings.json").read_text()
        self.assertIn('"dock_charge": false', saved)

    def test_long_text_is_shrunk_to_fit(self):
        messages = app_dock.text_messages("ABCDEFGHIJKLMNOPQRST", "FFFFFF")
        self.assertTrue(messages)
        with self.assertRaises(ValueError):
            app_dock.text_messages("A" * 30, "FFFFFF")


if __name__ == "__main__":
    unittest.main()
