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
import re
import struct
from collections.abc import Iterable
from contextlib import ExitStack
from dataclasses import dataclass
from pathlib import Path

from loguru import logger

from ajazz_linux import device_lock, protocol

SYSFS_HIDRAW = Path("/sys/class/hidraw")

# Report descriptor must declare vendor usage page 0xFFFF, usage 0x02.
# In descriptor bytes that is "06 FF FF" followed by "09 02".
VENDOR_USAGE_BYTES = bytes.fromhex("06FFFF0902")

# ioctl codes from <linux/hidraw.h>: _IOC(direction, 'H', nr, length).
_IOC_READ = 2
_IOC_READ_WRITE = 3
_HIDRAW_TYPE = ord("H")
_SET_FEATURE_NR = 0x06
_GET_FEATURE_NR = 0x07
# HIDIOCGRDESCSIZE, HIDIOCGRDESC and HIDIOCGRAWINFO: ask the open file
# which device it is (report descriptor, bus/vendor/product).
_DESCRIPTOR_SIZE_NR = 0x01
_DESCRIPTOR_NR = 0x02
_RAW_INFO_NR = 0x03
_MAX_DESCRIPTOR = 4096  # HID_MAX_DESCRIPTOR_SIZE in the kernel


@dataclass(frozen=True)
class HidrawDevice:
    """One ``hidraw`` interface of a supported device.

    Attributes:
        node: Device file, for example ``/dev/hidraw3``.
        interface: USB interface number of this ``hidraw`` node.
        product: USB product ID (for AJAZZ, a key of
            ``protocol.PRODUCT_IDS``).
    """

    node: Path
    interface: int
    product: int = protocol.DOCK_PRODUCT_ID


def _ioctl_code(number: int, length: int,
                direction: int = _IOC_READ_WRITE) -> int:
    """Build a hidraw ioctl request code for ``length`` bytes."""
    return (
        (direction << 30)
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


def _has_usage(device_dir: Path, usage: bytes) -> bool:
    """Check that the report descriptor contains the ``usage`` bytes."""
    try:
        descriptor = (device_dir / "report_descriptor").read_bytes()
    except OSError:
        return False
    return usage in descriptor


def find_interfaces(vendor: int, products: Iterable[int], interface: int,
                    usage: bytes,
                    sysfs_root: Path = SYSFS_HIDRAW) -> list[HidrawDevice]:
    """List every ``hidraw`` node of one kind of command interface.

    A node matches when all three agree: the USB vendor and product ID,
    the USB interface number and the usage bytes in its report
    descriptor. Only files in ``/sys`` are read; nothing is sent.

    Args:
        vendor: USB vendor ID, for example ``0x3151``.
        products: Accepted USB product IDs.
        interface: USB interface number of the command interface.
        usage: Bytes the report descriptor must contain.
        sysfs_root: Folder to scan; tests pass a fake folder here.

    Returns:
        Matching devices sorted by node name (may be empty).
    """
    found = []
    for entry in sorted(sysfs_root.glob("hidraw*")):
        device_dir = entry / "device"
        ids = _read_ids(device_dir)
        if ids is None or ids[0] != vendor or ids[1] not in products:
            continue
        number = _interface_number(device_dir)
        if number != interface:
            logger.debug("{}: interface {} skipped", entry.name, number)
            continue
        if not _has_usage(device_dir, usage):
            logger.debug("{}: no vendor usage, skipped", entry.name)
            continue
        found.append(HidrawDevice(Path("/dev") / entry.name, number, ids[1]))
    return found


def find_docks(sysfs_root: Path = SYSFS_HIDRAW) -> list[HidrawDevice]:
    """List every ``hidraw`` node that is the dock's command interface.

    Args:
        sysfs_root: Folder to scan; tests pass a fake folder here.

    Returns:
        Matching devices sorted by node name (may be empty).
    """
    found = find_interfaces(protocol.VENDOR_ID, protocol.PRODUCT_IDS,
                            protocol.INTERFACE_NUMBER, VENDOR_USAGE_BYTES,
                            sysfs_root)
    logger.debug("Found {} dock interface(s)", len(found))
    return found


def _device_ids(fd: int) -> tuple[int, int]:
    """Return ``(vendor, product)`` of the open hidraw file ``fd``."""
    info = bytearray(8)  # struct hidraw_devinfo: u32 bus, s16, s16
    fcntl.ioctl(fd, _ioctl_code(_RAW_INFO_NR, 8, _IOC_READ), info, True)
    _bus, vendor, product = struct.unpack("<Ihh", info)
    return vendor & 0xFFFF, product & 0xFFFF


def _descriptor(fd: int) -> bytes:
    """Return the report descriptor of the open hidraw file ``fd``."""
    size = bytearray(4)
    fcntl.ioctl(fd, _ioctl_code(_DESCRIPTOR_SIZE_NR, 4, _IOC_READ),
                size, True)
    length = min(int.from_bytes(size, "little"), _MAX_DESCRIPTOR)
    buffer = bytearray(4 + _MAX_DESCRIPTOR)  # u32 size + data
    buffer[:4] = length.to_bytes(4, "little")
    code = _ioctl_code(_DESCRIPTOR_NR, len(buffer), _IOC_READ)
    fcntl.ioctl(fd, code, buffer, True)
    return bytes(buffer[4:4 + length])


def check_endpoint(fd: int, product: int, vendor: int = protocol.VENDOR_ID,
                   usage: bytes = VENDOR_USAGE_BYTES) -> None:
    """Make sure the open file is the expected command interface.

    The file itself is asked (not ``/sys``), so the answer is about
    exactly the device that will receive the messages. By default it
    checks for the AJAZZ dock or mouse; other devices pass their own
    ``vendor`` and ``usage``.

    Raises:
        PermissionError: If it is another device or another interface.
        OSError: If the device cannot answer (for example unplugged).
    """
    ids = _device_ids(fd)
    if ids != (vendor, product):
        raise PermissionError(
            f"unexpected device {ids[0]:04x}:{ids[1]:04x}, nothing sent")
    if usage not in _descriptor(fd):
        raise PermissionError("not the command interface, nothing sent")


class FeatureChannel:
    """Open ``hidraw`` file that can send and read feature reports.

    Use it as a context manager so the file is always closed::

        with FeatureChannel(Path("/dev/hidraw3")) as channel:
            channel.send(report)

    While the channel is open, the device lock is held (see
    :mod:`ajazz_linux.device_lock`), so no other program can talk to
    the same device in between. All messages go through the locked
    file itself; the path is never opened a second time.
    """

    def __init__(self, node: Path, product: int | None = None) -> None:
        """Remember the device; the file is opened on ``__enter__``.

        Args:
            node: Device file, for example ``/dev/hidraw3``.
            product: Expected USB product ID. When given, the open file
                is checked to be that AJAZZ device and its command
                interface before anything is sent.
        """
        self._node = node
        self._product = product
        self._fd: int | None = None
        self._cleanup = ExitStack()

    def __enter__(self) -> "FeatureChannel":
        """Take the device lock and use the locked file for messages.

        Raises:
            device_lock.DeviceBusy: If another program keeps the device
                busy (it is an ``OSError``, like a failed open).
            device_lock.DeviceReplaced: If another device took the name.
            PermissionError: If the file is not the expected device.
        """
        with ExitStack() as stack:
            fd = stack.enter_context(device_lock.transaction(self._node))
            if self._product is not None:
                check_endpoint(fd, self._product)
            # Everything worked: keep the lock and the file until exit.
            self._fd = fd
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
