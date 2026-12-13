"""Tests for message layouts and the battery answer decoder."""

import unittest
from datetime import datetime

from ajazz_linux import protocol


def percent_of(*head: int) -> int | None:
    """Decode a fake answer and return only the charge level."""
    return protocol.parse_battery_reply(reply(*head)).percent


def reply(*head: int, length: int = 65) -> bytes:
    """Build a fake battery answer: given first bytes, then zeros."""
    data = bytearray(length)
    data[:len(head)] = bytes(head)
    return bytes(data)


class RequestTests(unittest.TestCase):
    """Outgoing messages and the safety check."""

    def test_battery_request_layout(self):
        request = protocol.build_battery_request()
        self.assertEqual(len(request), 65)
        self.assertEqual(request[:2], b"\x00\xf7")
        self.assertFalse(any(request[2:]))
        self.assertTrue(protocol.is_approved_request(request))

    def test_clock_request_layout(self):
        moment = datetime(2026, 12, 13, 17, 5, 9)
        request = protocol.build_clock_request(moment)
        self.assertEqual(request[1], 0x28)
        self.assertEqual(request[8], 0xD7)
        expected = bytes((0x07, 0xEA, 12, 13, 17, 5, 9))
        self.assertEqual(request[9:16], expected)
        self.assertFalse(any(request[16:]))
        self.assertTrue(protocol.is_approved_request(request))

    def test_clock_matches_windows_reference(self):
        # Same bytes as DockClockReport.Create on Windows
        # for 2026-01-02 03:04:05.
        expected = bytearray(65)
        expected[1], expected[8] = 0x28, 0xD7
        expected[9:16] = bytes((0x07, 0xEA, 1, 2, 3, 4, 5))
        actual = protocol.build_clock_request(datetime(2026, 1, 2, 3, 4, 5))
        self.assertEqual(actual, bytes(expected))

    def test_unknown_or_damaged_messages_are_refused(self):
        unknown = bytearray(65)
        unknown[1] = 0x50
        bad_battery = bytearray(protocol.build_battery_request())
        bad_battery[5] = 1
        bad_clock = bytearray(protocol.build_clock_request(datetime.now()))
        bad_clock[11] = 13  # month 13
        for report in (unknown, bad_battery, bad_clock, b"\x00\xf7"):
            self.assertFalse(protocol.is_approved_request(bytes(report)))

    def test_bad_length_and_year_raise(self):
        with self.assertRaises(ValueError):
            protocol.build_battery_request(10)
        with self.assertRaises(ValueError):
            protocol.build_clock_request(datetime(2019, 1, 1))


class ParserTests(unittest.TestCase):
    """Decoding of the report 0x05 answer."""

    def test_short_format(self):
        self.assertEqual(percent_of(5, 0, 0, 83), 83)

    def test_zero_and_out_of_range_are_unknown(self):
        self.assertIsNone(percent_of(5, 0, 0, 0))
        self.assertIsNone(percent_of(5, 0, 0, 101))

    def test_linux_report_id_zero(self):
        self.assertEqual(percent_of(0, 0, 0, 55), 55)

    def test_read_buffer_asks_for_report_zero(self):
        buffer = protocol.build_battery_read_buffer()
        self.assertEqual(bytes(buffer), bytes(65))

    def test_wrong_report_id(self):
        self.assertIsNone(percent_of(4, 0, 0, 50))

    def test_mouse_status_accepted(self):
        answer = reply(5, 1, 0, 77, 0, 0, 1, 2, 0, 0)
        self.assertEqual(protocol.parse_battery_reply(answer).percent, 77)

    def test_mouse_status_flags_block_value(self):
        offline = reply(5, 1, 0, 77, 0, 1, 1, 2, 0, 0)
        cannot_send = reply(5, 1, 0, 77, 0, 0, 0, 2, 0, 0)
        booting = reply(5, 1, 0, 77, 0, 0, 1, 2, 0, 1)
        for answer in (offline, cannot_send, booting):
            self.assertIsNone(protocol.parse_battery_reply(answer).percent)

    def test_owner_aj159_linux_answer(self):
        # Real answer from the owner's AJ159 dock on Linux (2026-12-13).
        answer = reply(0, 0, 0, 0x5A, 1, 0, 1, 2)
        self.assertEqual(protocol.parse_battery_reply(answer).percent, 90)

    def test_owner_aj159_asleep_keeps_last_value_in_reason(self):
        # Real answer while the owner's AJ159 slept for 18 minutes.
        result = protocol.parse_battery_reply(reply(0, 0, 0, 0x64, 1, 1, 1, 2))
        self.assertIsNone(result.percent)
        self.assertIn("last known 100%", result.reason)
        self.assertEqual(result.last_known, 100)

    def test_owner_aj159_zero_answer(self):
        # Prefix seen on the owner's AJ159: 05 00 00 00 01 00 01 02.
        answer = reply(5, 0, 0, 0, 1, 0, 1, 2)
        result = protocol.parse_battery_reply(answer)
        self.assertIsNone(result.percent)


if __name__ == "__main__":
    unittest.main()
