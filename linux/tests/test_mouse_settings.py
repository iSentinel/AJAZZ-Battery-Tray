"""Tests for mouse setting writes (byte layouts from USB captures)."""

import contextlib
import unittest
from pathlib import Path
from unittest import mock

from ajazz_linux import mouse_settings, protocol
from ajazz_linux.hidraw import HidrawDevice

CABLE = HidrawDevice(Path("/dev/hidraw5"), 2, 0x4026)

# 0xD3 answer after a factory reset (message bytes 0-53, rest zero).
FACTORY_OPTIONS = bytes.fromhex(
    "d3 00 00 00 00 00 00 2c"
    " 00 01 02 00 00 00 0c 01 01 00 00 00 00 00 00 00 03 03 04 00"
    " ff ff ff 00 01 00 00 00 ff ff ff 00 14 00 05 00 14 00 05 00"
    " 00 00 64 64 01 00").ljust(64, b"\0")

# 0x54 write from the web driver through the dock (2026-12-13):
# stage 7 of 8 active, DPI 400 ... 3200, 50, 0, then stage colors.
CAPTURED_DPI_WRITE = bytes.fromhex(
    "54 00 06 08 00 00 00 9d"
    " 90 01 20 03 b0 04 40 06 60 09 80 0c 32 00 00 00"
    " 90 01 20 03 b0 04 40 06 60 09 80 0c 32 00 00 00"
    " ff 00 00 00 ff 00 00 00 ff 00 ff ff ff ff 00 ff 00 ff ff 00 00"
    " 00 ff 00")  # last byte filled in: the note of the capture had 63


def dpi_answer(write: bytes) -> bytes:
    """The 0xD4 answer that matches a 0x54 write (same data bytes)."""
    return bytes((0xD4, 0, 0, write[3])) + bytes(4) + write[8:]


class BuilderTests(unittest.TestCase):
    """Writes match the official drivers byte for byte."""

    def test_options_write_header_and_copy(self):
        message = protocol.build_options_write(FACTORY_OPTIONS, 0x02)
        self.assertEqual(message[1:9],
                         bytes.fromhex("53 00 00 00 00 00 00 ac"))
        expected = bytearray(FACTORY_OPTIONS[8:])
        expected[1] = 0x02  # message byte 9: polling rate
        self.assertEqual(message[9:], bytes(expected))
        self.assertTrue(protocol.is_approved_request(message))

    def test_dpi_write_matches_capture(self):
        message = protocol.build_dpi_write(
            dpi_answer(CAPTURED_DPI_WRITE), 6,
            [400, 800, 1200, 1600, 2400, 3200, 50, 0])
        self.assertEqual(message[1:], CAPTURED_DPI_WRITE)

    def test_factory_reset(self):
        message = protocol.build_factory_reset()
        self.assertEqual(message[1:9],
                         bytes.fromhex("02 00 00 00 00 00 00 fd"))
        self.assertTrue(protocol.is_approved_request(message))


class SafetyTests(unittest.TestCase):
    """Broken or risky writes are refused before sending."""

    def test_good_dpi_write(self):
        message = protocol.build_dpi_write(
            dpi_answer(CAPTURED_DPI_WRITE), 1, [800, 1600, 3200])
        self.assertTrue(protocol.is_approved_request(message))

    def test_bad_writes_are_refused(self):
        answer = dpi_answer(CAPTURED_DPI_WRITE)
        bad = [
            protocol.build_options_write(FACTORY_OPTIONS, 0x03),  # no rate
            protocol.build_dpi_write(answer, 3, [800, 1600]),  # stage
            protocol.build_dpi_write(answer, 0, [800, 0]),  # zero DPI
            protocol.build_dpi_write(answer, 0, [800, 30000]),  # too high
        ]
        other_profile = bytearray(protocol.build_dpi_write(answer, 0, [800]))
        other_profile[2] = 1
        bad.append(bytes(other_profile))
        for message in bad:
            self.assertFalse(protocol.is_approved_request(message))


class FlowTests(unittest.TestCase):
    """Read, write, read back."""

    def setUp(self):
        self.before = mouse_settings.MouseSettings(
            FACTORY_OPTIONS, dpi_answer(CAPTURED_DPI_WRITE))
        patcher = mock.patch.object(mouse_settings, "_send_write",
                                    return_value=True)
        self.send = patcher.start()
        self.addCleanup(patcher.stop)
        # The fake device file does not exist; the lock has its own tests.
        no_lock = mock.patch.object(
            mouse_settings.device_lock, "transaction",
            side_effect=lambda *_args, **_kwargs: contextlib.nullcontext())
        no_lock.start()
        self.addCleanup(no_lock.stop)

    def read_back(self, *results):
        """Make read_settings return ``results`` one after another."""
        patcher = mock.patch.object(mouse_settings, "read_settings",
                                    side_effect=list(results))
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_rate_confirmed(self):
        options = bytearray(FACTORY_OPTIONS)
        options[protocol.RATE_INDEX] = 0x02
        after = mouse_settings.MouseSettings(bytes(options), self.before.dpi)
        self.read_back(self.before, after)
        self.assertTrue(mouse_settings.set_rate(CABLE, 500))
        self.assertEqual(self.send.call_args.args[1][1 + 9], 0x02)

    def test_rate_not_kept_is_reported(self):
        self.read_back(self.before, self.before)
        self.assertFalse(mouse_settings.set_rate(CABLE, 500))

    def test_unknown_rate_sends_nothing(self):
        self.read_back(self.before)
        self.assertFalse(mouse_settings.set_rate(CABLE, 300))
        self.send.assert_not_called()

    def test_values_read_from_answers(self):
        self.assertEqual(self.before.rate_code, 0x01)
        self.assertEqual(self.before.dpi_values[:3], [400, 800, 1200])


if __name__ == "__main__":
    unittest.main()
