"""Battery level of the AULA L99 keyboard through its 2.4 GHz dongle.

The dongle shows up as USB ``05AC:024F`` ("2.4G Dongle"). Its USB
interface 3 has the vendor usage page ``FF60``, usage ``0x61``, with
32-byte input and output reports and no report ID. The keyboard answers
one question there: "what is the battery level?".

* Question (33 bytes, byte 0 is the report ID 0):
  ``00 20 01 00 ... 00 21`` - command ``20``, sub-command ``01``, and
  the last byte is the sum of the two.
* Answer (32 bytes): ``20 01 00 PP ...`` where ``PP`` is the charge in
  percent (1-100); ``0`` means the keyboard has no reading yet.

Checked on the owner's keyboard on Windows and on Linux (94%, answer
``20 01 00 5e ... 7f`` about 0.6-0.9 s after the question). A sleeping
keyboard, or one switched to the cable or Bluetooth, does not answer.

Other AULA keyboards (and some Apple keyboards) use the same USB IDs,
so this reading is only done when the user turns it on (see
``config.Settings.aula_l99`` and the ``--aula-l99`` option). Only the
battery question can be sent from here; the file is checked to be the
right interface before it is sent.
"""

import os
import select
from pathlib import Path

from loguru import logger

from ajazz_linux import device_lock, hidraw
from ajazz_linux.protocol import BatteryResult

VENDOR_ID = 0x05AC
DONGLE_PRODUCT_ID = 0x024F
INTERFACE_NUMBER = 3
# Report descriptor bytes for "usage page FF60, usage 0x61".
USAGE_BYTES = bytes.fromhex("0660FF0961")

BODY_LENGTH = 32
BATTERY_COMMAND = 0x20
BATTERY_SUBCOMMAND = 0x01

# The answer came 0.6-0.9 s after the question on Linux; 2 s leaves
# room for a slow answer without mistaking it for a sleeping keyboard.
REPLY_TIMEOUT = 2.0
# Other reports can arrive on the same interface; look at a few.
MAX_REPLIES = 3
LABEL = "AULA L99"


def battery_request() -> bytes:
    """Return the battery question: report ID 0 and 32 bytes."""
    report = bytearray(BODY_LENGTH + 1)
    report[1] = BATTERY_COMMAND
    report[2] = BATTERY_SUBCOMMAND
    report[-1] = BATTERY_COMMAND + BATTERY_SUBCOMMAND
    return bytes(report)


def decode_battery_reply(report: bytes) -> int | None:
    """Return the percent from one input report, or ``None``.

    ``None`` means the report is something else (another message from
    the keyboard), or the keyboard has no reading yet (value 0).
    """
    if len(report) == BODY_LENGTH + 1 and report[0] == 0:
        report = report[1:]  # some systems keep the report ID 0 in front
    if len(report) != BODY_LENGTH:
        return None
    if tuple(report[:3]) != (BATTERY_COMMAND, BATTERY_SUBCOMMAND, 0):
        return None
    percent = report[3]
    return percent if 1 <= percent <= 100 else None


def find_dongles(
        sysfs_root: Path = hidraw.SYSFS_HIDRAW) -> list[hidraw.HidrawDevice]:
    """List the dongle's battery interface (reads only files in /sys)."""
    return hidraw.find_interfaces(VENDOR_ID, {DONGLE_PRODUCT_ID},
                                  INTERFACE_NUMBER, USAGE_BYTES, sysfs_root)


def _send(fd: int, report: bytes) -> None:
    """Write one output report; only the battery question is allowed.

    Raises:
        PermissionError: For any other report.
        OSError: If the system accepted only a part of it.
    """
    if report != battery_request():
        raise PermissionError("refusing to send an unapproved report")
    sent = os.write(fd, report)
    if sent != len(report):
        raise OSError(f"only {sent} of {len(report)} bytes sent")


def _wait_for_percent(fd: int) -> tuple[int | None, int]:
    """Read up to :data:`MAX_REPLIES` reports and look for the answer.

    Returns:
        ``(percent, reports_seen)``; percent is ``None`` when no valid
        answer came. Stops at the first silence of
        :data:`REPLY_TIMEOUT` seconds.
    """
    for seen in range(MAX_REPLIES):
        ready, _, _ = select.select([fd], [], [], REPLY_TIMEOUT)
        if not ready:
            return None, seen
        report = os.read(fd, 64)
        logger.debug("L99 report: {}", report.hex(" "))
        percent = decode_battery_reply(report)
        if percent is not None:
            return percent, seen + 1
    return None, MAX_REPLIES


def read_battery(device: hidraw.HidrawDevice) -> BatteryResult:
    """Ask the keyboard for its charge through the dongle, once.

    Never raises for device problems: they are returned as the reason.
    """
    try:
        with device_lock.transaction(device.node) as fd:
            hidraw.check_endpoint(fd, DONGLE_PRODUCT_ID, VENDOR_ID,
                                  USAGE_BYTES)
            _send(fd, battery_request())
            percent, seen = _wait_for_percent(fd)
    except OSError as error:
        return BatteryResult(None, f"not readable: {error}")
    if percent is not None:
        return BatteryResult(percent, "dongle")
    if seen == 0:
        return BatteryResult(None, "no answer (keyboard asleep, or on "
                                   "cable or Bluetooth)")
    return BatteryResult(None, "no battery value in the answer")
