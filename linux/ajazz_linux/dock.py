"""High-level actions for the AJAZZ 8K dock: battery and clock.

These functions combine the byte layouts from :mod:`protocol` with the
device access from :mod:`hidraw`. They catch device errors and turn
them into plain results, so callers (CLI, daemon) stay simple.
"""

import time
from datetime import datetime

from loguru import logger

from ajazz_linux import protocol
from ajazz_linux.hidraw import FeatureChannel, HidrawDevice

# Pause between "prepare battery status" and reading the answer.
# Same value as the Windows version uses for normal polling.
BATTERY_REPLY_DELAY = 0.03


def _query_once(
    channel: FeatureChannel, length: int
) -> protocol.BatteryResult:
    """Send one battery request of ``length`` bytes and decode the answer."""
    channel.send(protocol.build_battery_request(length))
    time.sleep(BATTERY_REPLY_DELAY)
    reply = channel.read(protocol.build_battery_read_buffer(length))
    logger.debug("Battery answer ({} bytes): {}", length, reply[:12].hex(" "))
    return protocol.parse_battery_reply(reply)


def read_battery(device: HidrawDevice) -> protocol.BatteryResult:
    """Ask the dock for the mouse battery level.

    Tries the same buffer sizes as the Windows version and stops at
    the first trustworthy answer.

    Args:
        device: Dock interface returned by :func:`hidraw.find_docks`.

    Returns:
        The first valid result, otherwise the last failure reason.
    """
    result = protocol.BatteryResult(None, "no attempt made")
    try:
        with FeatureChannel(device.node) as channel:
            for length in protocol.BATTERY_REPORT_LENGTHS:
                try:
                    result = _query_once(channel, length)
                except OSError as error:
                    result = protocol.BatteryResult(
                        None, f"transfer failed ({length} bytes): {error}"
                    )
                logger.debug("{}: {}", device.node, result.reason)
                if result.percent is not None:
                    break
    except OSError as error:
        result = protocol.BatteryResult(None, f"cannot open device: {error}")
    return result


def sync_clock(device: HidrawDevice, moment: datetime | None = None) -> bool:
    """Set the dock screen clock to local time.

    Args:
        device: Dock interface returned by :func:`hidraw.find_docks`.
        moment: Time to send; defaults to the current local time.

    Returns:
        ``True`` when the dock accepted the message. The dock sends no
        confirmation, so check the screen to be sure.
    """
    moment = moment or datetime.now()
    report = protocol.build_clock_request(moment)
    try:
        with FeatureChannel(device.node) as channel:
            channel.send(report)
    except OSError as error:
        logger.warning("{}: clock update failed: {}", device.node, error)
        return False
    logger.info("{}: clock set to {:%Y-%m-%d %H:%M:%S}", device.node, moment)
    return True
