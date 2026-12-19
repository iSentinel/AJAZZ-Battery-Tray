"""Tests for the translated texts."""

import unittest

from ajazz_linux import i18n


class LanguageTests(unittest.TestCase):
    """Language choice and text lookup."""

    def tearDown(self):
        i18n.set_language("en")

    def test_detect(self):
        self.assertEqual(i18n.detect_language({"LANG": "ru_RU.UTF-8"}), "ru")
        self.assertEqual(i18n.detect_language(
            {"LANGUAGE": "uk:en", "LANG": "ru_RU.UTF-8"}), "uk")
        self.assertEqual(i18n.detect_language({"LANG": "de_DE.UTF-8"}), "en")
        self.assertEqual(i18n.detect_language({}), "en")

    def test_every_language_has_every_text(self):
        for code, texts in i18n.TEXTS.items():
            with self.subTest(code):
                self.assertEqual(set(texts), set(i18n.TEXTS["en"]))

    def test_lookup(self):
        i18n.set_language("ru")
        self.assertEqual(i18n.tr("asleep", percent=99),
                         "спит, последний заряд 99%")
        self.assertEqual(i18n.tr("mouse status: ok"), "mouse status: ok")


if __name__ == "__main__":
    unittest.main()
