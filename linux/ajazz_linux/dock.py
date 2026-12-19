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


def _query_once(channel: FeatureChannel) -> protocol.BatteryResult:
    """Send one battery request and decode the answer."""
    channel.send(protocol.build_battery_request())
    time.sleep(BATTERY_REPLY_DELAY)
    reply = channel.read(protocol.build_battery_read_buffer())
    logger.debug("Battery answer: {}", reply[:12].hex(" "))
    return protocol.parse_battery_reply(reply)


def read_battery(device: HidrawDevice) -> protocol.BatteryResult:
    """Ask the dock for the mouse battery level.

    Args:
        device: Dock interface returned by :func:`hidraw.find_docks`.

    Returns:
        The decoded result; ``percent`` is ``None`` with a reason when
        the device could not be reached or the answer is not usable.
    """
    try:
        with FeatureChannel(device.node, device.product) as channel:
            result = _query_once(channel)
    except OSError as error:
        result = protocol.BatteryResult(None, f"transfer failed: {error}")
    logger.debug("{}: {}", device.node, result.reason)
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
    if device.product != protocol.DOCK_PRODUCT_ID:
        return False
    moment = moment or datetime.now()
    report = protocol.build_clock_request(moment)
    try:
        with FeatureChannel(device.node, device.product) as channel:
            channel.send(report)
    except OSError as error:
        logger.warning("{}: clock update failed: {}", device.node, error)
        return False
    logger.info("{}: clock set to {:%Y-%m-%d %H:%M:%S}", device.node, moment)
    return True
