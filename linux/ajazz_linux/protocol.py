"""Byte layouts of the AJAZZ 8K dock (USB ``3151:5007``) messages.

This module only builds and checks byte buffers. It never talks to a
device, so every rule here can be tested without hardware.

Buffer layout is the same as on Windows and in Linux ``hidraw``:
byte 0 is the HID report ID, the message itself starts at byte 1.

Outgoing messages that may be sent:

* ``0xF7`` - "please prepare battery status" (all other bytes zero).
* ``0x28`` - "set the clock on the dock screen" (date and time).
* Read-only questions about the mouse (identity, firmware version,
  mouse options, DPI table); see ``INFO_COMMANDS``.
  They only ask; none of them changes a setting.
* Dock screen messages: picture upload (``0xA5`` header, ``0x25``
  data) and ``0xAC`` "show your own date and time again".
* Mouse setting writes, only when the user asks for a change (see
  :mod:`ajazz_linux.mouse_settings`): ``0x53`` options (polling
  rate), ``0x54`` DPI stages and ``0x02`` factory reset. Each one is
  checked field by field below.

Any other outgoing buffer is refused by :func:`is_approved_request`.
"""

from dataclasses import dataclass
from datetime import datetime

# Dock identity, as seen by the operating system.
VENDOR_ID = 0x3151
# USB product IDs that use these messages, with a short connection
# name. The AJ159 on a cable has the same command interface as the
# dock (identical HID descriptors, checked 2026-12-13).
DOCK_PRODUCT_ID = 0x5007
PRODUCT_IDS = {
    DOCK_PRODUCT_ID: "2.4 GHz",  # AJAZZ 2.4G 8K dock
    # AJ159 APEX or AJ179 APEX plugged in with a cable; both mice use
    # this same ID (AJ179 checked 2026-12-18).
    0x4026: "USB cable",
}
# The dock has several USB interfaces; only number 2 understands
# the battery and clock messages.
INTERFACE_NUMBER = 2

# The dock's command interface has a single 64-byte feature report
# without a report ID (seen in the AJ159 dock descriptor on Linux).
# On Linux we read it with report number 0: the kernel then keeps
# byte 0 as 0x00 and puts the 64 data bytes at positions 1..64.
# The Windows app asks for report 0x05 and gets 0x05 back in byte 0;
# the data positions are the same, so both values are accepted.
LINUX_READ_REPORT_ID = 0x00
REPLY_REPORT_IDS = (0x00, 0x05)
BATTERY_COMMAND = 0xF7
# "Hand me the mouse's answer": the 8K dock forwards a question to the
# mouse over the radio; once its status shows "ready" (message byte 0,
# buffer byte 1, becomes 1), this message makes the next read return
# the mouse's answer. All other bytes are zero (web driver capture).
FETCH_COMMAND = 0xFC
CLOCK_COMMAND = 0x28
# Fixed marker byte that the dock expects inside the clock message.
CLOCK_MARKER = 0xD7

# Read-only "get" questions, exactly as the official AJAZZ web driver
# sends them to the AJ159 (USB capture on Linux, 2026-12-13). A "get"
# code is the matching "set" code plus 0x80; only "get" codes are
# listed here, so no setting can be changed through this list.
INFO_COMMANDS = {
    0x8F: "device identity",
    0x80: "firmware version",
    0xD3: "mouse options",
    0xD4: "DPI table",
}
# Mouse model number: bytes 1..2 of the 0x8F "device identity" answer,
# a 2-byte number stored low byte first. Each model answers with its
# own number, on a cable and through the dock alike:
# AJ159 "8f db 06 ..." (2026-12-13), AJ179 "8f 3c 07 ..." (2026-12-18).
# Byte 5 is not the model: on the AJ179 it is 06 on a cable and 05
# through the dock (the AJ159 on a cable also gave 06).
# The dock's USB revision is not used for this: it belongs to the
# dock, not to the mouse paired with it.
MOUSE_MODELS = {
    0x06DB: "AJ159 APEX",
    0x073C: "AJ179 APEX",
}
# Dock screen picture upload (official Windows program, USB capture):
# a header with the size and the screen rectangle, then data frames.
PICTURE_HEADER_COMMAND = 0xA5
PICTURE_DATA_COMMAND = 0x25
# Data bytes carried by one picture data frame.
PICTURE_CHUNK = 56
# The dock screen is 128 x 128 pixels (full-screen upload in a capture).
MAX_PICTURE_EDGE = 128
# "Erase" in the official program: full-screen size with an all-zero
# rectangle, followed by zero data frames.
CLEAR_SIZE = MAX_PICTURE_EDGE * MAX_PICTURE_EDGE * 2
# "Clear Screen" in the official program: drop the uploaded picture
# and show the dock's own date and time again. Same shape as a
# read-only question (zeros and a check byte). The dock answers
# "ac aa aa 55 55", shows a progress bar for about 9 seconds and then
# reports "05 2c 00 00" on interface 1 (USB capture, 2026-12-14).
SCREEN_CLOCK_COMMAND = 0xAC

# Mouse setting writes (web driver and Windows program captures,
# 2026-12-13/14). A write is a copy of the matching answer ("get"
# code minus 0x80) with the wanted bytes changed; the check byte
# covers message bytes 0-6 only. The mouse keeps the values at once,
# there is no separate "save".
OPTIONS_WRITE_COMMAND = 0x53   # copy of the 0xD3 answer
DPI_WRITE_COMMAND = 0x54       # copy of the 0xD4 answer
FACTORY_RESET_COMMAND = 0x02   # "02 00 00 00 00 00 00 fd"
# Message byte of the polling rate inside 0xD3/0x53.
RATE_INDEX = 9
# Polling-rate codes of the AJ-series protocol (vendor table).
RATE_CODES = {
    0x08: 125, 0x04: 250, 0x02: 500, 0x01: 1000,
    0x84: 2000, 0x82: 4000, 0x81: 8000,
}
# DPI table inside 0xD4/0x54: up to 8 stages, each a 2-byte number
# (low byte first); X values at message bytes 8-23, the same values
# again (Y) at 24-39, stage colors (3 bytes each) at 40-63.
MAX_DPI_STAGES = 8
DPI_X_OFFSET, DPI_Y_OFFSET = 8, 24
MAX_DPI = 26000

# Position of the check byte inside the 64-byte message (see
# :func:`info_checksum`). Buffer index is one more (report ID first).
INFO_CHECK_INDEX = 7

# Allowed buffer sizes (report ID byte + message body).
# 65 = 1 report ID byte + the dock's 64-byte feature report.
MIN_REPORT_LENGTH = 65
MAX_REPORT_LENGTH = 256

# Years accepted in a clock message; anything else is a mistake.
MIN_CLOCK_YEAR = 2020
MAX_CLOCK_YEAR = 2099


@dataclass(frozen=True)
class BatteryResult:
    """Outcome of decoding one battery answer.

    Attributes:
        percent: Charge level 1..100, or ``None`` when the answer
            does not contain a trustworthy value.
        reason: Short human-readable explanation, used in logs.
        last_known: While the mouse sleeps, the last charge 1..100 the
            dock remembers (may be out of date); otherwise ``None``.
    """

    percent: int | None
    reason: str
    last_known: int | None = None


def _check_length(length: int) -> None:
    """Raise ``ValueError`` when ``length`` is not an allowed size."""
    if not MIN_REPORT_LENGTH <= length <= MAX_REPORT_LENGTH:
        raise ValueError(
            f"report length must be {MIN_REPORT_LENGTH}.."
            f"{MAX_REPORT_LENGTH}, got {length}"
        )


def build_battery_request(length: int = MIN_REPORT_LENGTH) -> bytes:
    """Return the "prepare battery status" message.

    Args:
        length: Full buffer size including the report ID byte.

    Returns:
        ``00 F7 00 00 ...`` padded with zeros to ``length`` bytes.
    """
    return _build_plain(BATTERY_COMMAND, length)


def build_fetch_request(length: int = MIN_REPORT_LENGTH) -> bytes:
    """Return the "hand me the mouse's answer" message.

    Layout: ``00 FC 00 00 ...`` (see ``FETCH_COMMAND``).
    """
    return _build_plain(FETCH_COMMAND, length)


def _build_plain(command: int, length: int) -> bytes:
    """Return ``00 <command>`` padded with zeros to ``length``."""
    _check_length(length)
    report = bytearray(length)
    report[1] = command
    return bytes(report)


def build_battery_read_buffer(length: int = MIN_REPORT_LENGTH) -> bytearray:
    """Return an empty buffer for reading the battery answer.

    The first byte tells the kernel which report to fetch; see
    ``LINUX_READ_REPORT_ID`` for why it is zero.
    """
    _check_length(length)
    buffer = bytearray(length)
    buffer[0] = LINUX_READ_REPORT_ID
    return buffer


def build_clock_request(
    moment: datetime, length: int = MIN_REPORT_LENGTH
) -> bytes:
    """Return the message that sets the dock clock.

    Layout (byte index: meaning)::

        1: 0x28 command     8: 0xD7 marker
        9-10: year (high byte first)
        11: month  12: day  13: hour  14: minute  15: second

    Args:
        moment: Local date and time to show on the dock.
        length: Full buffer size including the report ID byte.

    Raises:
        ValueError: If the year is outside 2020..2099 or the length
            is not allowed.
    """
    _check_length(length)
    if not MIN_CLOCK_YEAR <= moment.year <= MAX_CLOCK_YEAR:
        raise ValueError(f"year {moment.year} is not supported")
    report = bytearray(length)
    report[1] = CLOCK_COMMAND
    report[8] = CLOCK_MARKER
    report[9] = moment.year >> 8
    report[10] = moment.year & 0xFF
    report[11:16] = bytes(
        (moment.month, moment.day, moment.hour, moment.minute, moment.second)
    )
    return bytes(report)


def info_checksum(report: bytes) -> int:
    """Return the check byte of a question message.

    The message starts at buffer byte 1 (byte 0 is the report ID).
    The check byte is 0xFF minus the sum of message bytes 0..6, low
    8 bits only, and goes into message byte 7. Example: question 0x80
    gives ``80 00 00 00 00 00 00 7F``. Rule taken from the web driver
    capture and checked on every question in it.
    """
    return (0xFF - sum(report[1:1 + INFO_CHECK_INDEX])) & 0xFF


def build_info_request(command: int,
                       length: int = MIN_REPORT_LENGTH) -> bytes:
    """Return a read-only question message (see ``INFO_COMMANDS``).

    Layout (buffer byte index: meaning)::

        1: command   2-7: zero   8: check byte   9 and later: zero

    Raises:
        ValueError: For an unknown command or a length that is not
            allowed.
    """
    if command not in INFO_COMMANDS:
        raise ValueError(f"0x{command:02X} is not a read-only question")
    return _build_checked(command, length)


def build_factory_reset(length: int = MIN_REPORT_LENGTH) -> bytes:
    """Return the "back to factory settings" message (``0x02``)."""
    return _build_checked(FACTORY_RESET_COMMAND, length)


def build_options_write(options_answer: bytes, rate_code: int) -> bytes:
    """Return an options write: the ``0xD3`` answer with a new rate.

    Args:
        options_answer: The 64-byte ``0xD3`` message (without report
            ID), as read from the mouse just before.
        rate_code: A key of ``RATE_CODES``.
    """
    report = bytearray(MIN_REPORT_LENGTH)
    report[1] = OPTIONS_WRITE_COMMAND
    report[9:] = _data_bytes(options_answer)
    report[1 + RATE_INDEX] = rate_code
    report[1 + INFO_CHECK_INDEX] = info_checksum(report)
    return bytes(report)


def build_dpi_write(dpi_answer: bytes, active: int,
                    values: list[int]) -> bytes:
    """Return a DPI write: the ``0xD4`` answer with new stages.

    Args:
        dpi_answer: The 64-byte ``0xD4`` message (without report ID),
            read just before; its stage colors are kept.
        active: Index of the stage to use now, counted from 0.
        values: DPI of each stage (1 to 8 numbers).
    """
    table = b"".join(value.to_bytes(2, "little") for value in values)
    table = table.ljust(2 * MAX_DPI_STAGES, b"\0")
    report = bytearray(MIN_REPORT_LENGTH)
    report[1:5] = bytes((DPI_WRITE_COMMAND, 0, active, len(values)))
    report[9:] = _data_bytes(dpi_answer)
    report[1 + DPI_X_OFFSET:1 + DPI_Y_OFFSET] = table
    report[1 + DPI_Y_OFFSET:1 + DPI_Y_OFFSET + len(table)] = table
    report[1 + INFO_CHECK_INDEX] = info_checksum(report)
    return bytes(report)


def _data_bytes(answer: bytes) -> bytes:
    """Return message bytes 8-63 of ``answer``, zero-filled if short."""
    size = MIN_REPORT_LENGTH - 1 - 8
    return bytes(answer[8:MIN_REPORT_LENGTH - 1]).ljust(size, b"\0")


def build_screen_clock_request(length: int = MIN_REPORT_LENGTH) -> bytes:
    """Return the "show your date and time again" message.

    Layout: ``00 AC 00 00 00 00 00 00 53 00 ...`` (see
    ``SCREEN_CLOCK_COMMAND``).
    """
    return _build_checked(SCREEN_CLOCK_COMMAND, length)


def _build_checked(command: int, length: int) -> bytes:
    """Return ``command``, zeros and the check byte at message byte 7."""
    _check_length(length)
    report = bytearray(length)
    report[1] = command
    report[1 + INFO_CHECK_INDEX] = info_checksum(report)
    return bytes(report)


def _all_zero(data: bytes) -> bool:
    """Return ``True`` when every byte in ``data`` is zero."""
    return not any(data)


def _is_valid_clock(report: bytes) -> bool:
    """Check that a clock message has the exact expected shape."""
    if report[8] != CLOCK_MARKER:
        return False
    if not (_all_zero(report[2:8]) and _all_zero(report[16:])):
        return False
    year = (report[9] << 8) | report[10]
    try:
        # datetime() raises ValueError for impossible dates, e.g. 31 Feb.
        datetime(year, *report[11:16])
    except ValueError:
        return False
    return MIN_CLOCK_YEAR <= year <= MAX_CLOCK_YEAR


def _is_valid_info(report: bytes) -> bool:
    """Check that a read-only question has the exact expected shape.

    Allowed: the command, zeros everywhere else, and a correct check
    byte at message byte 7.
    """
    check = 1 + INFO_CHECK_INDEX
    if not (_all_zero(report[2:check]) and _all_zero(report[check + 1:])):
        return False
    return report[check] == info_checksum(report)


def _picture_size(left: int, top: int, right: int, bottom: int) -> int:
    """Bytes in a picture rectangle (2 per pixel); 0 if it is invalid."""
    if not (0 <= left < right <= MAX_PICTURE_EDGE
            and 0 <= top < bottom <= MAX_PICTURE_EDGE):
        return 0
    return (right - left) * (bottom - top) * 2


def _is_valid_picture_header(report: bytes) -> bool:
    """Check a picture header: fixed bytes, size matching the rectangle."""
    body = report[1:]
    size = body[4] | (body[5] << 8)
    if bytes(body[1:4]) != b"\x00\x01\x00" or body[6] != 0:
        return False
    rectangle = body[8:12]
    expected = CLEAR_SIZE if not any(rectangle) else _picture_size(*rectangle)
    if size == 0 or size != expected:
        return False
    if not _all_zero(body[12:]):
        return False
    return body[INFO_CHECK_INDEX] == info_checksum(report)


def _is_valid_picture_data(report: bytes) -> bool:
    """Check a picture data frame: fixed bytes, length, zero padding."""
    body = report[1:]
    length = body[6]
    if bytes(body[1:4]) != b"\x00\x01\x00":
        return False
    if not 1 <= length <= PICTURE_CHUNK:
        return False
    if not _all_zero(body[8 + length:]):
        return False
    return body[INFO_CHECK_INDEX] == info_checksum(report)


def is_approved_request(report: bytes) -> bool:
    """Final safety check before anything is sent to the dock.

    Only a zero-filled battery request, a well-formed clock message,
    a well-formed read-only question or a well-formed dock screen
    message, or a supported mouse setting write (including reset)
    can pass. This checks the message format, not target identity.
    """
    if not MIN_REPORT_LENGTH <= len(report) <= MAX_REPORT_LENGTH:
        return False
    if report[0] != 0:
        return False
    if report[1] in (BATTERY_COMMAND, FETCH_COMMAND):
        return _all_zero(report[2:])
    if report[1] == CLOCK_COMMAND:
        return _is_valid_clock(report)
    if report[1] in INFO_COMMANDS or report[1] == SCREEN_CLOCK_COMMAND:
        return _is_valid_info(report)
    if report[1] == PICTURE_HEADER_COMMAND:
        return _is_valid_picture_header(report)
    if report[1] == PICTURE_DATA_COMMAND:
        return _is_valid_picture_data(report)
    return _is_valid_setting_write(report)


def _is_valid_setting_write(report: bytes) -> bool:
    """Check a mouse setting write (options, DPI or factory reset)."""
    if report[1] == FACTORY_RESET_COMMAND:
        return _is_valid_info(report)
    if report[1] == OPTIONS_WRITE_COMMAND:
        return (_is_valid_header(report)
                and report[1 + RATE_INDEX] in RATE_CODES)
    if report[1] == DPI_WRITE_COMMAND:
        return _is_valid_dpi_write(report)
    return False


def _is_valid_header(report: bytes, fields: int = 0) -> bool:
    """Message bytes 1-6 zero (after ``fields`` used ones), check ok."""
    check = 1 + INFO_CHECK_INDEX
    return (_all_zero(report[2 + fields:check])
            and report[check] == info_checksum(report))


def _is_valid_dpi_write(report: bytes) -> bool:
    """Profile 0, active stage inside the count, sane DPI numbers."""
    body = report[1:MIN_REPORT_LENGTH]
    profile, active, count = body[1], body[2], body[3]
    if profile != 0 or not 0 <= active < count <= MAX_DPI_STAGES:
        return False
    if not _is_valid_header(report, fields=3):
        return False
    x_values = body[DPI_X_OFFSET:DPI_Y_OFFSET]
    y_values = body[DPI_Y_OFFSET:DPI_Y_OFFSET + 2 * MAX_DPI_STAGES]
    numbers = [int.from_bytes(x_values[i:i + 2], "little")
               for i in range(0, 2 * count, 2)]
    return x_values == y_values and all(0 < n <= MAX_DPI for n in numbers)


def _is_mouse_status_reply(reply: bytes) -> bool:
    """Detect the newer "mouse status" answer of shared receivers.

    Field positions (after the report ID byte):
    1 data ready, 2 keyboard battery, 3 mouse battery, 4 keyboard link,
    5 mouse link (0 = online), 6 ready to send, 7 device type
    (2 = mouse, 3 = mouse and keyboard), 9 radio start-up flag.
    """
    return (
        len(reply) >= 10
        and reply[1] <= 1
        and reply[4] <= 1
        and reply[5] <= 1
        and reply[6] <= 1
        and reply[7] in (2, 3)
        and reply[9] <= 1
    )


def _decode_mouse_status(reply: bytes) -> BatteryResult:
    """Read the mouse battery only when the mouse link flags are good.

    Confirmed on the AJ159 dock (2026-12-13): byte 5 is 0 while the
    mouse is in use and 1 while it sleeps.

    The "data ready" flag (byte 1) is not checked: the AJ159 dock on
    Linux answers ``00 00 00 5a 01 00 01 02`` with a stable charge in
    byte 3 while that flag stays 0. The official web driver also reads
    the charge independently of this flag. A zero charge is still
    treated as "no reading".
    """
    if reply[5] != 0:
        # Seen on the AJ159: byte 5 is 1 while the mouse sleeps, and
        # byte 3 keeps the last charge the dock received.
        last = reply[3] if 1 <= reply[3] <= 100 else None
        reason = "mouse status: mouse asleep or offline"
        if last is not None:
            reason += f" (last known {last}%)"
        return BatteryResult(None, reason, last)
    checks = (
        (reply[6] != 1, "mouse status: mouse cannot send"),
        (reply[9] != 0, "mouse status: radio still starting"),
    )
    for failed, reason in checks:
        if failed:
            return BatteryResult(None, reason)
    return _range_check(reply[3], "mouse status")


def _range_check(value: int, source: str) -> BatteryResult:
    """Accept 1..100 as a charge level; 0 means "no reading"."""
    if value == 0:
        return BatteryResult(None, f"{source}: battery field is zero")
    if value > 100:
        return BatteryResult(None, f"{source}: battery field out of range")
    return BatteryResult(value, f"{source}: ok")


def parse_battery_reply(reply: bytes) -> BatteryResult:
    """Decode the answer to the battery request.

    Two answer formats are known:

    * Mouse status (shared receivers): see :func:`_is_mouse_status_reply`.
    * Short format: ``<id> 00 00 <percent> ...``.

    Byte 0 is the report ID: ``00`` on Linux, ``05`` on Windows.

    Returns:
        A :class:`BatteryResult`; ``percent`` is ``None`` when the
        value cannot be trusted (sleeping mouse, zero, bad flags).
    """
    if len(reply) < 4:
        return BatteryResult(None, "answer too short")
    if reply[0] not in REPLY_REPORT_IDS:
        return BatteryResult(None, "unexpected report ID")
    if reply[1] == BATTERY_COMMAND:
        # Seen on the AJ159 on a cable: the request comes back as is.
        return BatteryResult(None, "no battery data (request repeated)")
    if _is_mouse_status_reply(reply):
        return _decode_mouse_status(reply)
    # The short layout can be zero-padded. A long reply with status
    # fields must never turn into a short reading on malformed flags.
    if len(reply) >= 10 and any(reply[4:10]):
        return BatteryResult(None, "invalid or non-mouse status")
    if reply[1] != 0 or reply[2] != 0:
        return BatteryResult(None, "short format: unexpected prefix")
    return _range_check(reply[3], "short format")
