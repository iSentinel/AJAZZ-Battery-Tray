"""Read-only device information: identity, firmware, options, DPI.

Each question from :data:`protocol.INFO_COMMANDS` is sent once and its
answer is decoded here. None of these questions changes a setting.

Answer layout (buffer byte 0 is the report ID, the 64-byte message
starts at byte 1). A real answer repeats the question code in message
byte 0. If it does not, the device answered something else, and
the answer is "no answer".

Through the 8K dock a question takes three steps (seen in the web
driver capture): send the question, poll the dock status until it
says "ready", then send ``protocol.FETCH_COMMAND`` and read the
mouse's answer.

Field positions come from a USB capture of the official AJAZZ web
driver talking to the AJ159 on a cable (2026-12-13). The AJ179 gave
answers with the same layout through its dock (2026-12-18). Fields marked
"unconfirmed" still need a capture that changes only that setting.
"""

import struct
import time
from dataclasses import dataclass

from loguru import logger

from ajazz_linux import protocol
from ajazz_linux.hidraw import FeatureChannel, HidrawDevice

# Pause before each read of the answer, and how many reads to try.
# The question itself is sent only once. The web driver reads the
# answer right after asking; the extra reads cover a slow device.
INFO_REPLY_DELAY = 0.08
INFO_READ_ATTEMPTS = 5

# Through the dock: how often and how many times to check whether the
# mouse has answered over the radio (about one second in total).
DOCK_READY_DELAY = 0.03
DOCK_READY_ATTEMPTS = 30


# Bit set in mouse options byte 12 while "ultra-fast mode" is on.
ULTRA_FAST_FLAG = 0x04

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


def _identity(body: bytes) -> str:
    """Identity answer: mouse model from bytes 1..2, then raw bytes 1..6.

    Only the model number is understood; the other bytes are shown
    as they are so that a new model can be added from this output.
    """
    number = _word(body, 1)
    model = protocol.MOUSE_MODELS.get(number, "unknown model")
    return f"{model} (model 0x{number:04X}); bytes {body[1:7].hex(' ')}"


def _firmware(body: bytes) -> str:
    """Firmware version: major in byte 2, minor in byte 1 (3.02)."""
    return f"{body[2]}.{body[1]:02X}"


def _mouse_options(body: bytes) -> str:
    """Polling rate (9), ultra-fast mode (12), sleep (40..47), lift-off (52).

    Polling rate position confirmed: in the capture the owner switched
    the rate and only byte 9 changed (01 -> 02 -> 08 -> 01). Byte 12
    went 00 -> 04 -> 00 when the owner toggled "ultra-fast mode", but
    also in a later capture without that switch, so it is unconfirmed.
    """
    hertz = protocol.RATE_CODES.get(body[protocol.RATE_INDEX])
    rate = f"{hertz} Hz" if hertz else f"code 0x{body[9]:02X}"
    bt_idle, bt_deep, radio_idle, radio_deep = struct.unpack_from(
        "<4H", body, 40)
    lift = LIFT_OFF_MM.get(body[52], f"code {body[52]}")
    fast = "on" if body[12] & ULTRA_FAST_FLAG else "off"
    return (f"polling rate {rate}; ultra-fast mode {fast} (unconfirmed); "
            f"sleep timers "
            f"2.4 GHz {radio_idle}/{radio_deep}, BT {bt_idle}/{bt_deep} "
            f"(unit unconfirmed); lift-off {lift} mm")


def _dpi_table(body: bytes) -> str:
    """Active stage (byte 2), stage count (byte 3), DPI list (8..23).

    Active stage confirmed: pressing the DPI button moved byte 2
    through 3, 4, 5, 0, 1, 2 with six stages (capture, 2026-12-13).
    """
    count = min(body[3], 8)
    values = struct.unpack_from(f"<{count}H", body, 8)
    listed = ", ".join(str(value) for value in values)
    return f"stage {body[2] + 1} of {count}: {listed}"


DECODERS = {
    0x8F: _identity,
    0x80: _firmware,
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
    if body == protocol.build_info_request(command)[1:]:
        return InfoAnswer(command, reply, None, "unchanged request echo")
    if not any(body[1:]):
        # Seen on the AJ159 on a cable (2026-12-13): the code comes
        # back with only zeros after it, which carries no value.
        return InfoAnswer(command, reply, None,
                          "empty answer (code repeated, no data)")
    return InfoAnswer(command, reply, DECODERS[command](body))


def _read_answer(channel: FeatureChannel, command: int) -> InfoAnswer:
    """Read until the answer to ``command`` appears (or give up)."""
    for attempt in range(1, INFO_READ_ATTEMPTS + 1):
        time.sleep(INFO_REPLY_DELAY)
        reply = channel.read(protocol.build_battery_read_buffer())
        logger.debug("0x{:02X} read {}: {}", command, attempt, reply.hex(" "))
        answer = parse_info_reply(command, reply)
        if answer.text is not None:
            break
    return answer


def _wait_dock_ready(channel: FeatureChannel) -> bool:
    """Poll the dock status until it reports the mouse answer is ready.

    The status (same message as the battery request) has 1 in buffer
    byte 1 once the mouse has answered over the radio.
    """
    for _attempt in range(DOCK_READY_ATTEMPTS):
        channel.send(protocol.build_battery_request())
        time.sleep(DOCK_READY_DELAY)
        status = channel.read(protocol.build_battery_read_buffer())
        if (len(status) >= 10 and status[0] in protocol.REPLY_REPORT_IDS
                and status[1] == 1):
            return True
    return False


def _ask(channel: FeatureChannel, command: int,
         through_dock: bool) -> InfoAnswer:
    """Send one question once and return its decoded answer.

    On a cable the mouse answers directly. Through the 8K dock the web
    driver waits for the dock's "ready" flag and then asks for the
    mouse's answer with ``FETCH_COMMAND``; the same steps are used here.
    """
    channel.send(protocol.build_info_request(command))
    if through_dock:
        if not _wait_dock_ready(channel):
            return InfoAnswer(command, b"", None,
                              "no answer (mouse did not reply via dock)")
        channel.send(protocol.build_fetch_request())
    return _read_answer(channel, command)


def read_info(device: HidrawDevice) -> list[InfoAnswer]:
    """Ask every read-only question once, in the web driver's order.

    Returns:
        Answers in the order asked. Stops early (returning what was
        read) if the device stops responding.
    """
    answers: list[InfoAnswer] = []
    through_dock = device.product == protocol.DOCK_PRODUCT_ID
    try:
        with FeatureChannel(device.node, device.product) as channel:
            for command in protocol.INFO_COMMANDS:
                answers.append(_ask(channel, command, through_dock))
    except OSError as error:
        logger.warning("{}: device info read failed: {}", device.node, error)
    return answers


def ask_one(device: HidrawDevice, command: int) -> InfoAnswer:
    """Ask one read-only question (``0xD3``, ``0xD4``...) and decode it."""
    through_dock = device.product == protocol.DOCK_PRODUCT_ID
    try:
        with FeatureChannel(device.node, device.product) as channel:
            return _ask(channel, command, through_dock)
    except OSError as error:
        logger.warning("{}: read failed: {}", device.node, error)
        return InfoAnswer(command, b"", None, f"transfer failed: {error}")
