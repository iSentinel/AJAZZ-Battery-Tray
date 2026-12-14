"""Tests for the dock screen picture messages."""

import unittest

from ajazz_linux import protocol, screen


class PictureMessageTests(unittest.TestCase):
    """Messages must match the official program byte for byte."""

    def setUp(self):
        # The owner's first drawing: 55 x 51 at row 34, column 28.
        pixels = b"\xff\xff" * (55 * 51)
        self.messages = screen.build_messages(34, 28, 55, 51, pixels)

    def test_full_screen_matches_capture(self):
        pixels = bytes(128 * 128 * 2)
        header = screen.build_messages(0, 0, 128, 128, pixels)[0]
        self.assertEqual(header[1:13], bytes.fromhex(
            "a5 00 01 00 00 80 00 d9 00 00 80 80"))

    def test_header_matches_capture(self):
        expected = bytes.fromhex("a5 00 01 00 ea 15 00 5a 1c 22 53 55")
        self.assertEqual(self.messages[0][1:13], expected)
        self.assertFalse(any(self.messages[0][13:]))

    def test_frames_match_capture(self):
        self.assertEqual(len(self.messages), 1 + 101)
        self.assertEqual(self.messages[1][1:9],
                         bytes.fromhex("25 00 01 00 00 00 38 a1"))
        self.assertEqual(self.messages[-1][1:9],
                         bytes.fromhex("25 00 01 00 64 00 0a 6b"))

    def test_every_message_passes_safety_check(self):
        self.assertTrue(all(protocol.is_approved_request(message)
                            for message in self.messages))

    def test_damaged_messages_are_refused(self):
        wrong_size = bytearray(self.messages[0])
        wrong_size[5] ^= 1
        too_long = bytearray(self.messages[1])
        too_long[7] = 57
        stray = bytearray(self.messages[-1])
        stray[60] = 1
        for report in (wrong_size, too_long, stray):
            self.assertFalse(protocol.is_approved_request(bytes(report)))

    def test_header_puts_column_before_row(self):
        header = screen.build_messages(50, 20, 68, 28, b"\0\0" * 1904)[0]
        self.assertEqual(header[9:13], bytes((20, 50, 88, 78)))

    def test_pixels_go_column_by_column(self):
        # 2 x 2 picture: a b / c d (row by row) -> a c b d.
        pixels = b"aabbccdd"
        frame = screen.build_messages(0, 0, 2, 2, pixels)[1]
        self.assertEqual(frame[9:17], b"aaccbbdd")

    def test_rectangle_off_screen_is_refused(self):
        header = screen.build_messages(120, 0, 50, 20, b"\0\0" * 1000)[0]
        self.assertFalse(protocol.is_approved_request(header))


class ClearTests(unittest.TestCase):
    """The erase upload matches the official program."""

    def test_clear_matches_capture(self):
        messages = screen.build_clear_messages()
        self.assertEqual(messages[0][1:13], bytes.fromhex(
            "a5 00 01 00 00 80 00 d9 00 00 00 00"))
        self.assertEqual(len(messages), 1 + 586)
        self.assertEqual(messages[-1][1:9],
                         bytes.fromhex("25 00 01 00 49 02 08 86"))
        self.assertTrue(all(protocol.is_approved_request(message)
                            for message in messages))


class ClockScreenTests(unittest.TestCase):
    """The "Clear Screen" message of the official program."""

    def test_matches_capture(self):
        message = protocol.build_screen_clock_request()
        self.assertEqual(message[1:9],
                         bytes.fromhex("ac 00 00 00 00 00 00 53"))
        self.assertFalse(any(message[9:]))
        self.assertTrue(protocol.is_approved_request(message))

    def test_extra_bytes_are_refused(self):
        message = bytearray(protocol.build_screen_clock_request())
        message[3] = 1
        self.assertFalse(protocol.is_approved_request(bytes(message)))


class DrawingTests(unittest.TestCase):
    """Colors and the dot font."""

    def test_rgb565_matches_capture(self):
        # The owner's red was sent as e8 a2.
        self.assertEqual(screen.rgb565("E81410"), b"\xe8\xa2")
        self.assertEqual(screen.rgb565("FFFFFF"), b"\xff\xff")

    def test_text_size(self):
        width, height, pixels = screen.render_text("90%", 2, "FFFFFF",
                                                   "000000")
        self.assertEqual((width, height), ((3 * 6 - 1) * 2, 14))
        self.assertEqual(len(pixels), width * height * 2)

    def test_unknown_character(self):
        with self.assertRaises(ValueError):
            screen.render_text("Ж", 1, "FFFFFF", "000000")

    def test_letters_and_lines(self):
        # "cpu 5%" over "ram 40%": 7 columns wide, two lines.
        width, height, pixels = screen.render_text("cpu 5%\nram 40%", 1,
                                                   "FFFFFF", "000000")
        self.assertEqual((width, height), (7 * 6 - 1, 7 * 2 + 1))
        self.assertEqual(len(pixels), width * height * 2)


if __name__ == "__main__":
    unittest.main()
