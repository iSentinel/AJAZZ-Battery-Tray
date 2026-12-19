"""Tests for the tray icon helpers (skipped when PyQt6 is missing)."""

import os
import unittest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

try:
    from PyQt6.QtWidgets import QApplication

    from ajazz_linux import app_battery, tray
except ImportError:  # PyQt6 is optional
    tray = None

from ajazz_linux import i18n  # noqa: E402
from ajazz_linux.daemon import Reading  # noqa: E402

# Expected texts below are English, whatever the system language.
i18n.set_language("en")

DOCK_ASLEEP = Reading("2.4 GHz /dev/hidraw3", None, "asleep", 99)
BT_FRESH = Reading("Bluetooth AJ159 APEX", 100, "BlueZ")


@unittest.skipIf(tray is None, "PyQt6 is not installed")
class TrayTests(unittest.TestCase):
    """Choice of the shown value, colors, texts and icon drawing."""

    def test_fresh_value_wins_over_sleeping_dock(self):
        self.assertIs(tray.pick_main([DOCK_ASLEEP, BT_FRESH]), BT_FRESH)
        self.assertIs(tray.pick_main([DOCK_ASLEEP]), DOCK_ASLEEP)
        self.assertIsNone(tray.pick_main([]))

    def test_colors(self):
        self.assertEqual(tray.badge_color(None), tray.GRAY)
        self.assertEqual(tray.badge_color(5), tray.RED)
        self.assertEqual(tray.badge_color(15), tray.AMBER)
        self.assertEqual(tray.badge_color(80), tray.GREEN)

    def test_menu_lines(self):
        self.assertEqual(app_battery.describe(BT_FRESH),
                         "Bluetooth AJ159 APEX: 100%")
        self.assertEqual(app_battery.describe(DOCK_ASLEEP),
                         "2.4 GHz /dev/hidraw3: asleep, last 99%")
        offline = Reading("Bluetooth AJ159 APEX", None, "not connected")
        self.assertEqual(app_battery.describe(offline),
                         "Bluetooth AJ159 APEX: not connected")

    def test_icon_is_drawn(self):
        app = QApplication.instance() or QApplication([])
        self.assertIsNotNone(app)
        self.assertFalse(tray.draw_icon("100", tray.GREEN).isNull())
        for style in ("number", "battery"):
            for main in (BT_FRESH, DOCK_ASLEEP, None):
                self.assertFalse(tray.make_icon(main, style).isNull())


if __name__ == "__main__":
    unittest.main()
