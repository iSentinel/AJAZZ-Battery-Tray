"""Battery level of Bluetooth devices, read from BlueZ.

When a Bluetooth mouse is paired and connected, Linux (BlueZ) reads the
standard battery service by itself and publishes the value on the
system D-Bus as ``org.bluez.Battery1.Percentage``. We only ask BlueZ
for that value; nothing is sent to the mouse.

The ``busctl`` tool (part of systemd) is used to talk to D-Bus, so no
extra Python packages are needed. Properties are read one device at a
time: asking BlueZ for all objects at once in JSON form fails on some
systems ("Failed to create new json object").
"""

import json
import re
import subprocess
from dataclasses import dataclass

from loguru import logger

BUSCTL = ("busctl", "--system")
BUSCTL_TIMEOUT = 10  # seconds
BLUEZ_SERVICE = "org.bluez"
DEVICE_INTERFACE = "org.bluez.Device1"
BATTERY_INTERFACE = "org.bluez.Battery1"
# Object path of a remote device, e.g. /org/bluez/hci0/dev_AA_BB_...
DEVICE_PATH = re.compile(r"^/org/bluez/hci\d+/dev_[0-9A-Fa-f_]+$")


@dataclass(frozen=True)
class BluetoothBattery:
    """Battery reading of one paired Bluetooth device.

    Attributes:
        name: Device name shown by the system (e.g. "AJ159 APEX").
        percent: Charge level 0..100 reported by BlueZ, or ``None``
            when the device is paired but not connected right now.
    """

    name: str
    percent: int | None


def _busctl(*args: str) -> str:
    """Run ``busctl --system <args>`` and return its output.

    Raises:
        OSError, subprocess.SubprocessError: If busctl is missing,
            times out or reports an error.
    """
    return subprocess.run(
        BUSCTL + args, capture_output=True, text=True,
        check=True, timeout=BUSCTL_TIMEOUT,
    ).stdout


def parse_device_paths(text: str) -> list[str]:
    """Pick remote device paths from ``busctl --list tree`` output."""
    return [line.strip() for line in text.splitlines()
            if DEVICE_PATH.match(line.strip())]


def parse_property_values(text: str) -> list:
    """Unwrap ``busctl --json=short get-property`` output.

    busctl prints one JSON object per property, for example
    ``{"type":"y","data":100}``; this returns the ``data`` values.
    """
    return [json.loads(line)["data"] for line in text.splitlines() if line]


def _get(path: str, interface: str, *names: str) -> list:
    """Read one or more properties of ``interface`` on ``path``."""
    output = _busctl("--json=short", "get-property",
                     BLUEZ_SERVICE, path, interface, *names)
    return parse_property_values(output)


def _read_device(path: str) -> BluetoothBattery | None:
    """Return the battery of one device, or ``None`` if it has none.

    A paired but disconnected device is returned with ``percent=None``.
    Connected devices without a battery service are skipped quietly
    (BlueZ reports an error for a missing battery).
    """
    alias, connected = _get(path, DEVICE_INTERFACE, "Alias", "Connected")
    if not connected:
        return BluetoothBattery(alias, None)
    try:
        (percent,) = _get(path, BATTERY_INTERFACE, "Percentage")
    except subprocess.CalledProcessError:
        logger.debug("{}: no battery information", alias)
        return None
    return BluetoothBattery(alias, int(percent))


def read_batteries(name_filter: str | None = None) -> list[BluetoothBattery]:
    """Return battery levels of Bluetooth devices.

    Args:
        name_filter: Keep only devices whose name contains this text
            (case does not matter). With a filter, matching devices that
            are paired but not connected are listed with
            ``percent=None``. Without a filter only connected devices
            are listed, to avoid a long list of unrelated devices.

    Returns:
        A possibly empty list. Errors are logged, not raised, because
        Bluetooth may simply be switched off.
    """
    try:
        paths = parse_device_paths(_busctl("--list", "tree", BLUEZ_SERVICE))
        found = [_read_device(path) for path in paths]
    except (OSError, subprocess.SubprocessError, ValueError) as error:
        logger.warning("Cannot read Bluetooth batteries: {}", error)
        return []
    batteries = [item for item in found if item is not None]
    if not name_filter:
        return [b for b in batteries if b.percent is not None]
    wanted = name_filter.lower()
    return [b for b in batteries if wanted in b.name.lower()]
