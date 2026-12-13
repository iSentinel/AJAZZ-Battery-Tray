"""Battery level of Bluetooth devices, read from BlueZ.

When a Bluetooth mouse is paired and connected, Linux (BlueZ) reads the
standard battery service by itself and publishes the value on the
system D-Bus as ``org.bluez.Battery1.Percentage``. We only ask BlueZ
for that value; nothing is sent to the mouse.

The ``busctl`` tool (part of systemd) is used to talk to D-Bus, so no
extra Python packages are needed.
"""

import json
import subprocess
from dataclasses import dataclass

from loguru import logger

BUSCTL_COMMAND = (
    "busctl", "--system", "--json=short", "call",
    "org.bluez", "/", "org.freedesktop.DBus.ObjectManager",
    "GetManagedObjects",
)
BUSCTL_TIMEOUT = 10  # seconds
DEVICE_INTERFACE = "org.bluez.Device1"
BATTERY_INTERFACE = "org.bluez.Battery1"


@dataclass(frozen=True)
class BluetoothBattery:
    """Battery reading of one connected Bluetooth device.

    Attributes:
        name: Device name shown by the system (e.g. "AJ159 APEX").
        percent: Charge level 0..100 reported by BlueZ.
    """

    name: str
    percent: int


def _value(properties: dict, key: str, default=None):
    """Unwrap one D-Bus property: busctl gives ``{"type": .., "data": ..}``."""
    item = properties.get(key)
    return item["data"] if isinstance(item, dict) else default


def parse_managed_objects(text: str) -> list[BluetoothBattery]:
    """Pick connected devices with a battery from ``busctl`` JSON output.

    Args:
        text: Output of the ``GetManagedObjects`` call in JSON form.

    Returns:
        One entry per connected device that publishes a battery level.
    """
    objects = json.loads(text)["data"][0]
    batteries = []
    for interfaces in objects.values():
        device = interfaces.get(DEVICE_INTERFACE)
        battery = interfaces.get(BATTERY_INTERFACE)
        if device is None or battery is None:
            continue
        if not _value(device, "Connected", False):
            continue
        name = _value(device, "Alias") or _value(device, "Name", "unknown")
        batteries.append(
            BluetoothBattery(name, int(_value(battery, "Percentage", 0)))
        )
    return batteries


def read_batteries(name_filter: str | None = None) -> list[BluetoothBattery]:
    """Return battery levels of connected Bluetooth devices.

    Args:
        name_filter: Keep only devices whose name contains this text
            (case does not matter). ``None`` keeps every device.

    Returns:
        A possibly empty list. Errors are logged, not raised, because
        Bluetooth may simply be switched off.
    """
    try:
        output = subprocess.run(
            BUSCTL_COMMAND, capture_output=True, text=True,
            check=True, timeout=BUSCTL_TIMEOUT,
        ).stdout
        batteries = parse_managed_objects(output)
    except (OSError, subprocess.SubprocessError,
            ValueError, KeyError) as error:
        logger.warning("Cannot read Bluetooth batteries: {}", error)
        return []
    if name_filter:
        wanted = name_filter.lower()
        batteries = [b for b in batteries if wanted in b.name.lower()]
    return batteries
