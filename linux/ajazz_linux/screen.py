"""Show a small picture on the 8K dock screen, or bring back its clock.

The layout was taken from a USB capture of the official AJAZZ program
(see ``docs/AJ159_PROTOCOL.md``):

1. Header: size in bytes and the screen rectangle (left, top, right,
   bottom; right and bottom are not included).
2. Data frames of 56 bytes, numbered from 0.

Pixels go column by column: each column from top to bottom, columns
from left to right, 2 bytes each in RGB565 with the high byte first.
(Sending them row by row showed the picture mirrored along the
diagonal, checked on the dock on 2026-12-14.)

:func:`show_clock` sends the official program's "Clear Screen"
message: the dock drops the picture and shows its own date and time
again (after a progress bar of about 9 seconds). An all-black upload
(:func:`build_clear_messages`) is not the same: it leaves a black
picture on the screen.

This changes what the dock shows. It is done by the ``screen`` command
and, for a low charge only, by the tray and daemon (see
:mod:`ajazz_linux.dock_charge`).
"""

import time

from loguru import logger

from ajazz_linux import protocol
from ajazz_linux.hidraw import FeatureChannel, HidrawDevice

# Timing copied from the official program (capture of its
# "Clear Screen" button): the first data frame goes about 0.24 s after
# the header, then one frame every 14 ms or so.
# Pause before reading the dock's answer to the header.
HEADER_REPLY_DELAY = 0.03
# Extra pause after that answer, before the first data frame.
FIRST_FRAME_DELAY = 0.2
# Pause between data frames.
FRAME_DELAY = 0.014

# 5 x 7 dot font for the characters the tray needs. Each row is a
# string; "#" is a lit dot.
FONT = {
    "0": (".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###."),
    "1": ("..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###."),
    "2": (".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####"),
    "3": ("#####", "...#.", "..#..", "...#.", "....#", "#...#", ".###."),
    "4": ("...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#."),
    "5": ("#####", "#....", "####.", "....#", "....#", "#...#", ".###."),
    "6": ("..##.", ".#...", "#....", "####.", "#...#", "#...#", ".###."),
    "7": ("#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#..."),
    "8": (".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###."),
    "9": (".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##.."),
    "%": ("##...", "##..#", "...#.", "..#..", ".#...", "#..##", "...##"),
    " ": (".....",) * 7,
}
FONT_WIDTH, FONT_HEIGHT = 5, 7


def rgb565(color: str) -> bytes:
    """Turn ``"RRGGBB"`` into 2 bytes of RGB565, high byte first."""
    red, green, blue = (int(color[i:i + 2], 16) for i in (0, 2, 4))
    value = ((red >> 3) << 11) | ((green >> 2) << 5) | (blue >> 3)
    return value.to_bytes(2, "big")


def render_text(text: str, scale: int, color: str,
                background: str) -> tuple[int, int, bytes]:
    """Draw ``text`` with the dot font.

    Returns:
        ``(width, height, pixels)``; one empty column between letters.

    Raises:
        ValueError: For a character the font does not have.
    """
    unknown = set(text) - set(FONT)
    if unknown:
        raise ValueError(f"cannot draw: {''.join(sorted(unknown))}")
    on, off = rgb565(color), rgb565(background)
    width = (len(text) * (FONT_WIDTH + 1) - 1) * scale
    rows = []
    for row in range(FONT_HEIGHT):
        dots = ".".join(FONT[char][row] for char in text)
        line = b"".join((on if dot == "#" else off) * scale for dot in dots)
        rows.extend([line] * scale)
    return width, FONT_HEIGHT * scale, b"".join(rows)


def build_clear_messages() -> list[bytes]:
    """Return the "erase" upload: black screen, all-zero rectangle.

    Same as the "erase" button of the official program.
    """
    return _build(bytes(4), bytes(protocol.CLEAR_SIZE))


def build_messages(top: int, left: int, width: int, height: int,
                   pixels: bytes) -> list[bytes]:
    """Return the header and data frames for one rectangle upload.

    Args:
        top: First screen row (0 is the top edge).
        left: First screen column (0 is the left edge).
        width: Picture width in pixels.
        height: Picture height in pixels.
        pixels: The picture row by row, as ``render_text`` returns it.
    """
    rectangle = bytes((left, top, left + width, top + height))
    return _build(rectangle, _by_columns(width, height, pixels))


def _by_columns(width: int, height: int, pixels: bytes) -> bytes:
    """Reorder a row-by-row picture into the column order the dock wants.

    Each pixel is 2 bytes. The result holds the first column from top to
    bottom, then the second column, and so on.
    """
    columns = []
    for column in range(width):
        for row in range(height):
            start = (row * width + column) * 2
            columns.append(pixels[start:start + 2])
    return b"".join(columns)


def _build(rectangle: bytes, pixels: bytes) -> list[bytes]:
    """Build the header with ``rectangle`` and the data frames."""
    report = bytearray(protocol.MIN_REPORT_LENGTH)
    report[1:5] = bytes((protocol.PICTURE_HEADER_COMMAND, 0, 1, 0))
    report[5:7] = len(pixels).to_bytes(2, "little")
    report[9:13] = rectangle
    report[8] = protocol.info_checksum(report)
    messages = [bytes(report)]
    for index in range(0, len(pixels), protocol.PICTURE_CHUNK):
        chunk = pixels[index:index + protocol.PICTURE_CHUNK]
        frame = bytearray(protocol.MIN_REPORT_LENGTH)
        frame[1:5] = bytes((protocol.PICTURE_DATA_COMMAND, 0, 1, 0))
        frame[5:7] = (index // protocol.PICTURE_CHUNK).to_bytes(2, "little")
        frame[7] = len(chunk)
        frame[8] = protocol.info_checksum(frame)
        frame[9:9 + len(chunk)] = chunk
        messages.append(bytes(frame))
    return messages


def show(device: HidrawDevice, messages: list[bytes]) -> bool:
    """Send one upload to the dock; ``True`` if the dock accepted it.

    The dock answers the header with byte 1 (message) set to 1.
    """
    try:
        with FeatureChannel(device.node) as channel:
            reply = _send_and_read(channel, messages[0])
            if reply[1] != protocol.PICTURE_HEADER_COMMAND or reply[2] != 1:
                logger.warning("{}: dock did not accept the picture",
                               device.node)
                return False
            time.sleep(FIRST_FRAME_DELAY)
            for frame in messages[1:]:
                channel.send(frame)
                time.sleep(FRAME_DELAY)
    except OSError as error:
        logger.warning("{}: picture upload failed: {}", device.node, error)
        return False
    logger.info("{}: picture sent ({} frames)", device.node,
                len(messages) - 1)
    return True


def show_clock(device: HidrawDevice) -> bool:
    """Make the dock drop the picture and show its date and time again.

    Returns:
        ``True`` when the dock confirmed (answer ``ac aa aa 55 55``).
    """
    try:
        with FeatureChannel(device.node) as channel:
            reply = _send_and_read(channel,
                                   protocol.build_screen_clock_request())
    except OSError as error:
        logger.warning("{}: clock screen request failed: {}",
                       device.node, error)
        return False
    if reply[1] != protocol.SCREEN_CLOCK_COMMAND:
        logger.warning("{}: dock did not confirm the clock screen",
                       device.node)
        return False
    logger.info("{}: dock returns to its date and time", device.node)
    return True


def _send_and_read(channel: FeatureChannel, message: bytes) -> bytearray:
    """Send ``message``, wait a moment and return the dock's answer."""
    channel.send(message)
    time.sleep(HEADER_REPLY_DELAY)
    reply = channel.read(protocol.build_battery_read_buffer())
    logger.debug("Dock answer: {}", reply[:16].hex(" "))
    return reply
