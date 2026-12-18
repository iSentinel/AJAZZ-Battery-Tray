"""The Plasma widget must not show old values as the current charge.

Runs the widget's own rule (``plasma/.../freshness.mjs``) on files
written by :func:`ajazz_linux.history.write_state`. Skipped when PyQt6
is missing.
"""

import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

try:
    from PyQt6.QtQml import QJSEngine
    from PyQt6.QtWidgets import QApplication
except ImportError:  # PyQt6 is optional
    QJSEngine = None

from ajazz_linux import history  # noqa: E402
from ajazz_linux.daemon import Reading  # noqa: E402

FRESHNESS_FILE = (Path(__file__).resolve().parents[1] / "plasma"
                  / "org.ajazz.battery" / "contents" / "ui"
                  / "freshness.mjs")


@unittest.skipIf(QJSEngine is None, "PyQt6 is not installed")
class WidgetFreshnessTests(unittest.TestCase):
    """Producer stops: values turn old. Producer comes back: fresh."""

    @classmethod
    def setUpClass(cls):
        # Same application type as the other Qt tests use.
        cls.app = QApplication.instance() or QApplication([])
        cls.engine = QJSEngine()
        cls.rule = cls.engine.importModule(str(FRESHNESS_FILE))
        if cls.rule.isError():
            raise AssertionError(cls.rule.toString())

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name) / "state.json"

    def write(self, moment: float) -> dict:
        """Write state.json as the tray would at ``moment``."""
        with mock.patch.object(history.time, "time", return_value=moment):
            history.write_state([Reading("dock", 77, "fresh")], self.path,
                                poll_interval=60)
        return json.loads(self.path.read_text())

    def is_fresh(self, state, now: float) -> bool:
        """Ask the widget's rule whether ``state`` is current at ``now``."""
        value = self.engine.toScriptValue(state)
        result = self.rule.property("isFresh").call([value, now])
        return result.toBool()

    def test_producer_stops_then_resumes(self):
        start = 1_800_000_000
        state = self.write(start)
        self.assertTrue(self.is_fresh(state, start + 30))
        # Tray closed: the file stays, but nobody renews it.
        self.assertFalse(self.is_fresh(state, state["valid_until"] + 1))
        # Tray started again and wrote a new file.
        later = start + 3600
        self.assertTrue(self.is_fresh(self.write(later), later + 30))

    def test_file_without_expiry_is_old(self):
        self.assertFalse(self.is_fresh({"readings": []}, 0))
        self.assertFalse(self.is_fresh(None, 0))


if __name__ == "__main__":
    unittest.main()
