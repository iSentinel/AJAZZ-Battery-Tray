"""Read-only device information: firmware, profile, polling rate, DPI.

Each question from :data:`protocol.INFO_COMMANDS` is sent once and its
answer is decoded here. None of these questions changes a setting.

Answer layout (buffer byte 0 is the report ID, the 64-byte message
starts at byte 1). A real answer repeats the question code in message
byte 0. If it does not, the dock answered something else (for example
its battery status), and the answer is reported as "no answer".

Whether the 8K dock passes these questions to the mouse over the
radio is not yet confirmed; the raw bytes are always kept so they can
be studied.
"""

import struct
import time
from dataclasses import dataclass

from loguru import logger

from ajazz_linux import protocol
from ajazz_linux.hidraw import FeatureChannel, HidrawDevice

# Pause before each read of the answer, and how many reads to try.
# The question itself is sent only once. First test on the AJ159 dock
# (2026-12-13): one read after 50 ms returned the battery status, so
# the answer may need more time to come back from the mouse.
INFO_REPLY_DELAY = 0.08
INFO_READ_ATTEMPTS = 5

# Polling-rate codes used by the AJ-series mouse protocol.
RATE_CODES = {
    0x08: 125, 0x04: 250, 0x02: 500, 0x01: 1000,
    0x84: 2000, 0x82: 4000, 0x81: 8000,
}

# Lift-off distance codes (mouse options, message byte 52).
LIFT_OFF_MM = {0: 1, 1: 2, 2: 3}


@dataclass(frozen=True)
class InfoAnswer:
    """One decoded answer.

    Attributes:
        command: Question code, e.g. ``0x80``.
        raw: Answer exactly as read, including the report ID byte.
        text: Plain description of the value, or ``None`` when the
            answer was missing or not understood.
        reason: Why ``text`` is ``None``; empty when it is not.
    """

    command: int
    raw: bytes
    text: str | None
    reason: str = ""


def _word(body: bytes, offset: int) -> int:
    """Read a 2-byte number stored low byte first at ``offset``."""
    return struct.unpack_from("<H", body, offset)[0]


def _firmware(body: bytes) -> str:
    """Firmware version: 2-byte number at message byte 1."""
    value = _word(body, 1)
    return f"0x{value:04X} ({value})"


def _profile(body: bytes) -> str:
    """Active profile number at message byte 1 (shown counting from 1)."""
    return f"profile {body[1] + 1}"


def _polling_rate(body: bytes) -> str:
    """Polling rate code at message byte 2."""
    hertz = RATE_CODES.get(body[2])
    return f"{hertz} Hz" if hertz else f"unknown code 0x{body[2]:02X}"


def _mouse_options(body: bytes) -> str:
    """Sleep timers (bytes 40..47, seconds) and lift-off (byte 52)."""
    bt_idle, bt_deep, radio_idle, radio_deep = struct.unpack_from(
        "<4H", body, 40)
    lift = LIFT_OFF_MM.get(body[52], f"code {body[52]}")
    return (f"sleep after {radio_idle} s (2.4 GHz) / {bt_idle} s (BT), "
            f"deep sleep after {radio_deep} s / {bt_deep} s, "
            f"lift-off {lift} mm")


def _dpi_table(body: bytes) -> str:
    """Active stage (byte 2), stage count (byte 3), DPI list (8..23)."""
    count = min(body[3], 8)
    values = struct.unpack_from(f"<{count}H", body, 8)
    listed = ", ".join(str(value) for value in values)
    return f"stage {body[2] + 1} of {count}: {listed}"


DECODERS = {
    0x80: _firmware,
    0x85: _profile,
    0x84: _polling_rate,
    0xD3: _mouse_options,
    0xD4: _dpi_table,
}


def parse_info_reply(command: int, reply: bytes) -> InfoAnswer:
    """Decode the answer to one read-only question.

    Args:
        command: The question code that was sent.
        reply: Buffer read from the dock (report ID byte + message).

    Returns:
        An :class:`InfoAnswer`; ``text`` is ``None`` when the dock did
        not answer this question.
    """
    if len(reply) < protocol.MIN_REPORT_LENGTH:
        return InfoAnswer(command, reply, None, "answer too short")
    body = reply[1:protocol.MIN_REPORT_LENGTH]
    if body[0] != command:
        return InfoAnswer(command, reply, None,
                          f"no answer (got code 0x{body[0]:02X})")
    if not any(body[1:]):
        # Seen on the AJ159 on a cable (2026-12-13): the code comes
        # back with only zeros after it, which carries no value.
        return InfoAnswer(command, reply, None,
                          "empty answer (code repeated, no data)")
    return InfoAnswer(command, reply, DECODERS[command](body))


def _ask(channel: FeatureChannel, command: int, profile: int) -> InfoAnswer:
    """Send one question once, then read until its answer appears.

    Reads up to ``INFO_READ_ATTEMPTS`` times; returns the first
    decoded answer, or the last "no answer" result.
    """
    channel.send(protocol.build_info_request(command, profile))
    for attempt in range(1, INFO_READ_ATTEMPTS + 1):
        time.sleep(INFO_REPLY_DELAY)
        reply = channel.read(protocol.build_battery_read_buffer())
        logger.debug("0x{:02X} read {}: {}", command, attempt, reply.hex(" "))
        answer = parse_info_reply(command, reply)
        if answer.text is not None:
            break
    return answer


def read_info(device: HidrawDevice) -> list[InfoAnswer]:
    """Ask every read-only question once, in a fixed order.

    The active profile is asked first, so the polling rate and DPI
    table are read for that profile (profile 1 if it is unknown).

    Returns:
        Answers in the order asked. Stops early (returning what was
        read) if the device stops responding.
    """
    answers: list[InfoAnswer] = []
    profile = 0
    try:
        with FeatureChannel(device.node) as channel:
            for command in (0x80, 0x85, 0x84, 0xD3, 0xD4):
                answer = _ask(channel, command, profile)
                if command == 0x85 and answer.text is not None:
                    profile = min(answer.raw[2], protocol.MAX_PROFILE)
                answers.append(answer)
    except OSError as error:
        logger.warning("{}: device info read failed: {}", device.node, error)
    return answers
