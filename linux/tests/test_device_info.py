"""Tests for the read-only device information questions and answers."""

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


# Real answers of the AJ159 on a cable, from the web driver capture
# (message bytes after the report ID; the rest of the 64 bytes is 0).
CAPTURED_D3 = bytes.fromhex(
    "d3 00 00 00 00 00 00 2c 00 01 02 00 00 00 0c 01"
    "01 00 00 00 00 00 00 00 03 03 04 00 ff ff ff 00"
    "01 00 00 00 ff ff ff 00 14 00 05 00 14 00 05 00"
    "00 00 64 64 01 00")
CAPTURED_D4 = bytes.fromhex(
    "d4 00 00 06 00 00 00 2b 90 01 20 03 b0 04 40 06"
    "60 09 80 0c 00 00 00 00 90 01 20 03 b0 04 40 06"
    "60 09 80 0c 00 00 00 00")


def captured(body: bytes) -> bytes:
    """Turn captured message bytes into a 65-byte Linux buffer."""
    return (b"\x00" + body).ljust(65, b"\x00")


class InfoRequestTests(unittest.TestCase):
    """Outgoing questions and the safety check."""

    def test_questions_match_web_driver(self):
        # Requests seen in the capture: code, six zeros, check byte.
        expected = {0x80: 0x7F, 0xD3: 0x2C, 0xD4: 0x2B, 0x8F: 0x70}
        for command, check in expected.items():
            request = protocol.build_info_request(command)
            self.assertEqual(request[1:9], bytes((command,)) + bytes(6)
                             + bytes((check,)))
            self.assertFalse(any(request[9:]))
            self.assertTrue(protocol.is_approved_request(request))

    def test_damaged_questions_are_refused(self):
        extra = bytearray(protocol.build_info_request(0x80))
        extra[10] = 1
        bad_sum = bytearray(protocol.build_info_request(0xD4))
        bad_sum[8] = 0
        stray = bytearray(protocol.build_info_request(0xD3))
        stray[2] = 1
        for report in (extra, bad_sum, stray):
            self.assertFalse(protocol.is_approved_request(bytes(report)))

    def test_set_codes_cannot_be_built(self):
        # 0x53 "set mouse options" (seen in the capture), 0x54 "set
        # DPI" and 0x04 "set polling rate" change settings.
        for command in (0x53, 0x54, 0x04, 0x02):
            with self.assertRaises(ValueError):
                protocol.build_info_request(command)


class InfoAnswerTests(unittest.TestCase):
    """Decoding answers."""

    def parse(self, command: int, fields: dict[int, int]) -> str | None:
        """Decode a fake answer and return its text."""
        return device_info.parse_info_reply(
            command, answer(command, fields)).text

    def test_identity_names_known_models(self):
        # Real answers: AJ159 on a cable, AJ179 through its dock.
        aj159 = captured(bytes.fromhex("8f db 06 00 00 06 00 70"))
        aj179 = captured(bytes.fromhex("8f 3c 07 00 00 05 00 70"))
        aj179_cable = captured(bytes.fromhex("8f 3c 07 00 00 06 00 70"))
        self.assertTrue(device_info.parse_info_reply(
            0x8F, aj179_cable).text.startswith("AJ179 APEX"))
        self.assertEqual(
            device_info.parse_info_reply(0x8F, aj159).text,
            "AJ159 APEX (model 0x06DB); bytes db 06 00 00 06 00")
        self.assertEqual(
            device_info.parse_info_reply(0x8F, aj179).text,
            "AJ179 APEX (model 0x073C); bytes 3c 07 00 00 05 00")

    def test_identity_unknown_model(self):
        text = self.parse(0x8F, {1: 0x34, 2: 0x12, 5: 0x01})
        self.assertEqual(text, "unknown model (model 0x1234); "
                               "bytes 34 12 00 00 01 00")

    def test_aj179_dock_answers(self):
        # Answers of the AJ179 through its dock, 2026-12-18.
        options = captured(bytes.fromhex(
            "d3 00 00 00 00 00 00 2c 00 81 02 00 00 00 0c 01"
            "01 00 00 00 00 00 00 00 03 03 04 07 00 00 00 00"
            "00 00 00 00 00 00 00 00 14 00 00 00 14 00 00 00"
            "00 00 64 64 01 00"))
        dpi = captured(bytes.fromhex(
            "d4 00 05 06 00 00 00 2b 90 01 20 03 b0 04 40 06"
            "60 09 80 0c"))
        self.assertEqual(
            device_info.parse_info_reply(0xD3, options).text,
            "polling rate 8000 Hz; ultra-fast mode off (unconfirmed); "
            "sleep timers 2.4 GHz 20/0, BT 20/0 (unit unconfirmed); "
            "lift-off 2 mm")
        self.assertEqual(
            device_info.parse_info_reply(0xD4, dpi).text,
            "stage 6 of 6: 400, 800, 1200, 1600, 2400, 3200")

    def test_firmware(self):
        self.assertEqual(self.parse(0x80, {1: 0x02, 2: 0x03}), "3.02")

    def test_captured_mouse_options(self):
        text = device_info.parse_info_reply(0xD3, captured(CAPTURED_D3)).text
        self.assertEqual(
            text, "polling rate 1000 Hz; ultra-fast mode off (unconfirmed); "
                  "sleep timers "
                  "2.4 GHz 20/5, BT 20/5 (unit unconfirmed); lift-off 2 mm")

    def test_ultra_fast_mode_on(self):
        body = bytearray(CAPTURED_D3)
        body[12] = 0x04  # value written by the official program
        text = device_info.parse_info_reply(0xD3, captured(bytes(body))).text
        self.assertIn("ultra-fast mode on", text)

    def test_captured_dpi_table(self):
        text = device_info.parse_info_reply(0xD4, captured(CAPTURED_D4)).text
        self.assertEqual(text, "stage 1 of 6: 400, 800, 1200, 1600, "
                               "2400, 3200")

    def test_other_answer_is_not_decoded(self):
        # The dock returns its battery status instead of an answer.
        status = bytes.fromhex("00 00 00 5a 01 00 01 02 00 00") + bytes(55)
        result = device_info.parse_info_reply(0x80, status)
        self.assertIsNone(result.text)
        self.assertEqual(result.reason, "no answer (got code 0x00)")

    def test_empty_echo_is_not_a_value(self):
        result = device_info.parse_info_reply(0xD3, answer(0xD3, {}))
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
        echo = answer(0x80, {})
        channel = FakeChannel([status, echo, answer(0x80, {1: 2, 2: 3})])
        result = device_info._ask(channel, 0x80, through_dock=False)
        self.assertEqual(result.text, "3.02")
        self.assertEqual(len(channel.sent), 1)

    def test_through_dock_waits_for_ready_then_fetches(self, _sleep):
        # Status replies from the capture: not ready, then ready.
        not_ready = captured(bytes.fromhex("00 00 64 01 00 01 02"))
        ready = captured(bytes.fromhex("01 00 64 01 00 01 02"))
        reply = captured(bytes.fromhex("80 02 03 00 00 00 00 7f"))
        channel = FakeChannel([not_ready, ready, reply])
        result = device_info._ask(channel, 0x80, through_dock=True)
        self.assertEqual(result.text, "3.02")
        self.assertEqual([sent[1] for sent in channel.sent],
                         [0x80, 0xF7, 0xF7, 0xFC])
        self.assertTrue(all(protocol.is_approved_request(sent)
                            for sent in channel.sent))

    def test_through_dock_gives_up_without_ready(self, _sleep):
        not_ready = captured(bytes.fromhex("00 00 64 01 01 01 02"))
        attempts = device_info.DOCK_READY_ATTEMPTS
        channel = FakeChannel([not_ready] * attempts)
        result = device_info._ask(channel, 0xD4, through_dock=True)
        self.assertIsNone(result.text)
        self.assertNotIn(0xFC, [sent[1] for sent in channel.sent])

    def test_gives_up_after_all_reads(self, _sleep):
        attempts = device_info.INFO_READ_ATTEMPTS
        channel = FakeChannel([answer(0x00, {})] * attempts)
        result = device_info._ask(channel, 0x80, through_dock=False)
        self.assertIsNone(result.text)
        self.assertEqual(len(channel.sent), 1)
        self.assertFalse(channel.replies)


if __name__ == "__main__":
    unittest.main()
