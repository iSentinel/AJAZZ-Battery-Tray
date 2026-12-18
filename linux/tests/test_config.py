"""Tests for the settings file."""

import tempfile
import unittest
from pathlib import Path

from ajazz_linux import config


class ConfigTests(unittest.TestCase):
    """Defaults, saving and broken files."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name) / "sub" / "settings.json"

    def test_defaults_without_file(self):
        self.assertEqual(config.load(self.path), config.Settings())

    def test_automatic_updates_on_by_default(self):
        self.assertTrue(config.Settings().automatic_updates)

    def test_save_and_load(self):
        wanted = config.Settings(dock_charge=False, icon_style="battery",
                                 automatic_updates=False)
        self.assertTrue(config.save(wanted, self.path))
        self.assertEqual(config.load(self.path), wanted)

    def test_wrong_values_keep_defaults(self):
        self.path.parent.mkdir(parents=True)
        self.path.write_text('{"dock_charge": "yes", "icon_style": "x"}')
        self.assertEqual(config.load(self.path), config.Settings())
        self.path.write_text("not json")
        self.assertEqual(config.load(self.path), config.Settings())


if __name__ == "__main__":
    unittest.main()
