"""Tests for the read-only device information questions and answers."""

import struct
import unittest
from unittest import mock

from ajazz_linux import device_info, protocol


def answer(command: int, fields: dict[int, int]) -> bytes:
    """Build a fake answer: report ID 0, echoed code, given bytes."""
    data = bytearray(65)
    data[1] = command
    for index, value in fields.items():
        data[1 + index] = value
    return bytes(data)


class InfoRequestTests(unittest.TestCase):
    """Outgoing questions and the safety check."""

    def test_every_question_is_approved(self):
        for command in protocol.INFO_COMMANDS:
            request = protocol.build_info_request(command, profile=2)
            self.assertTrue(protocol.is_approved_request(request))

    def test_profile_only_in_profile_questions(self):
        rate = protocol.build_info_request(0x84, profile=3)
        firmware = protocol.build_info_request(0x80, profile=3)
        self.assertEqual((rate[2], rate[64]), (3, 3))
        self.assertEqual((firmware[2], firmware[64]), (0, 0))

    def test_damaged_questions_are_refused(self):
        extra = bytearray(protocol.build_info_request(0x80))
        extra[10] = 1
        bad_sum = bytearray(protocol.build_info_request(0x84, profile=1))
        bad_sum[64] = 0
        stray = bytearray(protocol.build_info_request(0x85))
        stray[2] = 1
        for report in (extra, bad_sum, stray):
            self.assertFalse(protocol.is_approved_request(bytes(report)))

    def test_set_codes_cannot_be_built(self):
        # 0x04 "set polling rate" and 0x54 "set DPI" change settings.
        for command in (0x04, 0x54, 0x02):
            with self.assertRaises(ValueError):
                protocol.build_info_request(command)
        with self.assertRaises(ValueError):
            protocol.build_info_request(0x84, profile=8)


class InfoAnswerTests(unittest.TestCase):
    """Decoding answers."""

    def parse(self, command: int, fields: dict[int, int]) -> str | None:
        """Decode a fake answer and return its text."""
        return device_info.parse_info_reply(
            command, answer(command, fields)).text

    def test_simple_values(self):
        self.assertEqual(self.parse(0x80, {1: 0x05, 2: 0x01}),
                         "0x0105 (261)")
        self.assertEqual(self.parse(0x85, {1: 1}), "profile 2")
        self.assertEqual(self.parse(0x84, {2: 0x81}), "8000 Hz")
        self.assertEqual(self.parse(0x84, {2: 0x33}), "unknown code 0x33")

    def test_mouse_options(self):
        fields = dict(enumerate(struct.pack("<4H", 60, 600, 30, 300), 40))
        fields[52] = 1
        self.assertEqual(
            self.parse(0xD3, fields),
            "sleep after 30 s (2.4 GHz) / 60 s (BT), deep sleep after "
            "300 s / 600 s, lift-off 2 mm")

    def test_dpi_table(self):
        fields = dict(enumerate(struct.pack("<3H", 400, 800, 1600), 8))
        fields.update({2: 1, 3: 3})
        self.assertEqual(self.parse(0xD4, fields),
                         "stage 2 of 3: 400, 800, 1600")

    def test_other_answer_is_not_decoded(self):
        # The dock may return its battery status instead of an answer.
        status = bytes.fromhex("00 00 00 5a 01 00 01 02") + bytes(57)
        result = device_info.parse_info_reply(0x80, status)
        self.assertIsNone(result.text)
        self.assertEqual(result.reason, "no answer (got code 0x00)")

    def test_empty_echo_is_not_a_value(self):
        result = device_info.parse_info_reply(0x85, answer(0x85, {}))
        self.assertIsNone(result.text)
        self.assertEqual(result.reason,
                         "empty answer (code repeated, no data)")

    def test_short_answer(self):
        result = device_info.parse_info_reply(0x80, b"\x00\x80")
        self.assertEqual(result.reason, "answer too short")


class FakeChannel:
    """Stands in for the dock: records sends, returns queued answers."""

    def __init__(self, replies: list[bytes]) -> None:
        self.sent: list[bytes] = []
        self.replies = replies

    def send(self, report: bytes) -> None:
        """Remember what was sent."""
        self.sent.append(report)

    def read(self, _buffer: bytearray) -> bytes:
        """Return the next queued answer."""
        return self.replies.pop(0)


@mock.patch.object(device_info.time, "sleep")
class AskTests(unittest.TestCase):
    """One question is sent once; the answer may need several reads."""

    def test_answer_on_second_read(self, _sleep):
        status = answer(0x00, {})
        echo = answer(0x85, {})
        channel = FakeChannel([status, echo, answer(0x85, {1: 2})])
        result = device_info._ask(channel, 0x85, 0)
        self.assertEqual(result.text, "profile 3")
        self.assertEqual(len(channel.sent), 1)

    def test_gives_up_after_all_reads(self, _sleep):
        attempts = device_info.INFO_READ_ATTEMPTS
        channel = FakeChannel([answer(0x00, {})] * attempts)
        result = device_info._ask(channel, 0x80, 0)
        self.assertIsNone(result.text)
        self.assertEqual(len(channel.sent), 1)
        self.assertFalse(channel.replies)


if __name__ == "__main__":
    unittest.main()
