"""Tests for picture files on the dock screen (skipped without PyQt6)."""

import os
import tempfile
import unittest
from pathlib import Path

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

try:
    from PyQt6.QtGui import QColor, QImage

    from ajazz_linux import image
except ImportError:  # PyQt6 is optional
    image = None


@unittest.skipIf(image is None, "PyQt6 is not installed")
class PictureFileTests(unittest.TestCase):
    """Size, color order and errors."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def save(self, width, height, color):
        """Write a one-color PNG and return its path."""
        picture = QImage(width, height, QImage.Format.Format_RGB32)
        picture.fill(QColor(color))
        path = self.folder / "picture.png"
        picture.save(str(path))
        return str(path)

    def test_big_picture_is_shrunk_and_keeps_shape(self):
        width, height, pixels = image.load_picture(self.save(256, 64, "#fff"))
        self.assertEqual((width, height), (128, 32))
        self.assertEqual(len(pixels), width * height * 2)

    def test_color_matches_official_program(self):
        # The owner's red from the capture was sent as e8 a2.
        _, _, pixels = image.load_picture(self.save(3, 3, "#E81410"))
        self.assertEqual(pixels[:2], b"\xe8\xa2")

    def test_not_a_picture(self):
        path = self.folder / "notes.txt"
        path.write_text("hello")
        with self.assertRaises(ValueError):
            image.load_picture(str(path))


if __name__ == "__main__":
    unittest.main()
