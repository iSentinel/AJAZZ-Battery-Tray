"""Finding the dock and exchanging feature reports through ``hidraw``.

Linux creates one ``/dev/hidrawN`` file per HID interface. Details
about each one live in ``/sys/class/hidraw/hidrawN/device``:

* ``uevent`` contains ``HID_ID=0003:00003151:00005007`` (bus:vendor:product);
* ``report_descriptor`` describes the reports the interface supports;
* the folder path tells which USB interface number it belongs to.

Feature reports are sent and read with two ``ioctl`` calls, exactly
like ``HidD_SetFeature``/``HidD_GetFeature`` on Windows. Nothing is
sent unless :func:`ajazz_linux.protocol.is_approved_request` agrees.
"""

import fcntl
import os
import re
from contextlib import ExitStack
from dataclasses import dataclass
from pathlib import Path

from loguru import logger

from ajazz_linux import device_lock, protocol

SYSFS_HIDRAW = Path("/sys/class/hidraw")

# Report descriptor must declare vendor usage page 0xFFFF, usage 0x02.
# In descriptor bytes that is "06 FF FF" followed by "09 02".
VENDOR_USAGE_BYTES = bytes.fromhex("06FFFF0902")

# ioctl codes from <linux/hidraw.h>: _IOC(READ|WRITE, 'H', nr, length).
_IOC_READ_WRITE = 3
_HIDRAW_TYPE = ord("H")
_SET_FEATURE_NR = 0x06
_GET_FEATURE_NR = 0x07


@dataclass(frozen=True)
class HidrawDevice:
    """One ``hidraw`` interface that belongs to the AJAZZ dock.

    Attributes:
        node: Device file, for example ``/dev/hidraw3``.
        interface: USB interface number of this ``hidraw`` node.
        product: USB product ID (a key of ``protocol.PRODUCT_IDS``).
    """

    node: Path
    interface: int
    product: int = protocol.DOCK_PRODUCT_ID


def _ioctl_code(number: int, length: int) -> int:
    """Build a hidraw feature ioctl request code for ``length`` bytes."""
    return (
        (_IOC_READ_WRITE << 30)
        | (length << 16)
        | (_HIDRAW_TYPE << 8)
        | number
    )


def _read_ids(device_dir: Path) -> tuple[int, int] | None:
    """Return ``(vendor, product)`` from the ``uevent`` file, if present."""
    try:
        text = (device_dir / "uevent").read_text()
    except OSError:
        return None
    match = re.search(r"HID_ID=\w+:(\w+):(\w+)", text)
    if match is None:
        return None
    return int(match.group(1), 16), int(match.group(2), 16)


def _interface_number(device_dir: Path) -> int | None:
    """Find the USB interface number from the sysfs folder path.

    The resolved path looks like ``.../1-2:1.2/0003:3151:5007.0009``;
    the part ``1.2`` means configuration 1, interface 2.
    """
    parent = device_dir.resolve().parent.name
    match = re.search(r":\d+\.(\d+)$", parent)
    return int(match.group(1)) if match else None


def _has_vendor_usage(device_dir: Path) -> bool:
    """Check that the report descriptor declares the vendor usage."""
    try:
        descriptor = (device_dir / "report_descriptor").read_bytes()
    except OSError:
        return False
    return VENDOR_USAGE_BYTES in descriptor


def find_docks(sysfs_root: Path = SYSFS_HIDRAW) -> list[HidrawDevice]:
    """List every ``hidraw`` node that is the dock's command interface.

    Args:
        sysfs_root: Folder to scan; tests pass a fake folder here.

    Returns:
        Matching devices sorted by node name (may be empty).
    """
    found = []
    for entry in sorted(sysfs_root.glob("hidraw*")):
        device_dir = entry / "device"
        ids = _read_ids(device_dir)
        if (ids is None or ids[0] != protocol.VENDOR_ID
                or ids[1] not in protocol.PRODUCT_IDS):
            continue
        interface = _interface_number(device_dir)
        if interface != protocol.INTERFACE_NUMBER:
            logger.debug("{}: interface {} skipped", entry.name, interface)
            continue
        if not _has_vendor_usage(device_dir):
            logger.debug("{}: no vendor usage, skipped", entry.name)
            continue
        found.append(
            HidrawDevice(Path("/dev") / entry.name, interface, ids[1]))
    logger.debug("Found {} dock interface(s)", len(found))
    return found


class FeatureChannel:
    """Open ``hidraw`` file that can send and read feature reports.

    Use it as a context manager so the file is always closed::

        with FeatureChannel(Path("/dev/hidraw3")) as channel:
            channel.send(report)

    While the file is open, the device lock is held (see
    :mod:`ajazz_linux.device_lock`), so no other program can talk to
    the same device in between.
    """

    def __init__(self, node: Path) -> None:
        """Remember the device path; the file is opened on ``__enter__``."""
        self._node = node
        self._fd: int | None = None
        self._cleanup = ExitStack()

    def __enter__(self) -> "FeatureChannel":
        """Take the device lock, then open the device file.

        Raises:
            device_lock.DeviceBusy: If another program keeps the device
                busy (it is an ``OSError``, like a failed open).
        """
        with ExitStack() as stack:
            stack.enter_context(device_lock.transaction(self._node))
            self._fd = os.open(self._node, os.O_RDWR)
            stack.callback(os.close, self._fd)
            # Everything worked: keep the lock and the file until exit.
            self._cleanup = stack.pop_all()
        return self

    def __exit__(self, *_exc_info: object) -> None:
        """Close the device file and free the device lock."""
        self._fd = None
        self._cleanup.close()

    def send(self, report: bytes) -> None:
        """Send one feature report after the safety check.

        Raises:
            PermissionError: If the report is not an approved message.
            OSError: If the kernel or device rejects the transfer.
        """
        if not protocol.is_approved_request(report):
            raise PermissionError("refusing to send an unapproved report")
        buffer = bytearray(report)
        code = _ioctl_code(_SET_FEATURE_NR, len(buffer))
        fcntl.ioctl(self._fd, code, buffer, True)

    def read(self, buffer: bytearray) -> bytes:
        """Read a feature report into ``buffer``.

        ``buffer[0]`` must hold the wanted report ID.

        Returns:
            The bytes actually returned by the device.
        """
        code = _ioctl_code(_GET_FEATURE_NR, len(buffer))
        count = fcntl.ioctl(self._fd, code, buffer, True)
        return bytes(buffer[:count])
