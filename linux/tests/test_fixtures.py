"""Check the decoder against the shared real dock answers.

The same file (``protocol/fixtures/dock_battery_replies.json`` at the
top of the repository) is used by the Windows tests, so all versions
of the app must agree on every answer listed there.
"""

import json
import unittest
from pathlib import Path

from ajazz_linux import protocol

FIXTURES = (Path(__file__).resolve().parents[2]
            / "protocol" / "fixtures" / "dock_battery_replies.json")


class SharedFixtureTests(unittest.TestCase):
    """Every shared answer must decode to the expected values."""

    def test_shared_replies(self):
        replies = json.loads(FIXTURES.read_text())["replies"]
        self.assertTrue(replies)
        for item in replies:
            with self.subTest(item["name"]):
                result = protocol.parse_battery_reply(
                    bytes.fromhex(item["bytes"]))
                self.assertEqual(result.percent, item["percent"])
                self.assertEqual(result.last_known, item["last_known"])


if __name__ == "__main__":
    unittest.main()
