"""Change mouse settings: polling rate, DPI stages, factory reset.

Only done when the user asks for it (``ajazz-linux mouse ...`` or the
Mouse tab of the application window). The steps copy what the
official drivers do (USB captures, 2026-12-13/14):

1. Read the current values (``0xD3`` options, ``0xD4`` DPI table).
2. Send a copy of that answer with only the chosen bytes changed
   (``0x53`` / ``0x54``). Through the dock the mouse must be awake,
   so the dock status is checked first.
3. Wait a moment and read again to check the mouse kept the values.

All steps of one change run as a single device transaction (see
:mod:`ajazz_linux.device_lock`): the tray, the daemon or another
command cannot talk to the device between "read" and "read again".
If the device is busy, nothing is sent and the change fails.

Factory reset (``0x02``) is the same as "Reset" in the official
program; it restores all settings, including DPI and polling rate.

Not offered yet, because the captures do not show clearly which byte
does what: debounce, double-click, sleep timers, lift-off and profile
switching.
"""

import functools
import time
from contextlib import ExitStack
from dataclasses import dataclass
from typing import Callable, TypeVar

from loguru import logger

from ajazz_linux import device_info, device_lock, dock, hidraw, protocol
from ajazz_linux.hidraw import FeatureChannel, HidrawDevice

# Seconds to wait after a write before reading back. The mouse reports
# "busy" for about 5 ms on a cable and 150-230 ms through the dock.
SETTLE_SECONDS = {True: 0.6, False: 0.15}  # key: through the dock

Result = TypeVar("Result")


def _one_transaction(busy_result: object) -> Callable:
    """Run the decorated function as one device transaction.

    The function must take the device as its first argument. When
    another program keeps the device busy, or the device file cannot
    be opened (unplugged, no permission), the function is not run, a
    warning is logged and ``busy_result`` is returned instead.
    """
    def decorate(function: Callable[..., Result]) -> Callable[..., Result]:
        @functools.wraps(function)
        def wrapper(device: HidrawDevice, *args, **kwargs):
            with ExitStack() as stack:
                try:
                    stack.enter_context(device_lock.transaction(device.node))
                except OSError as error:  # includes DeviceBusy
                    logger.warning("{}: nothing sent: {}", device.node,
                                   error)
                    return busy_result
                # Locked: run the whole change before the lock is freed.
                return function(device, *args, **kwargs)
        return wrapper
    return decorate


@dataclass(frozen=True)
class MouseSettings:
    """Current options and DPI table, as 64-byte messages."""

    options: bytes
    dpi: bytes

    @property
    def rate_code(self) -> int:
        """Polling rate code (see ``protocol.RATE_CODES``)."""
        return self.options[protocol.RATE_INDEX]

    @property
    def active_stage(self) -> int:
        """Index of the DPI stage in use, counted from 0."""
        return self.dpi[2]

    @property
    def dpi_values(self) -> list[int]:
        """DPI of every stage."""
        count = min(self.dpi[3], protocol.MAX_DPI_STAGES)
        start = protocol.DPI_X_OFFSET
        return [int.from_bytes(self.dpi[start + 2 * i:start + 2 * i + 2],
                               "little") for i in range(count)]


def find_mouse() -> HidrawDevice | None:
    """Refuse ambiguous setting changes, including cable plus receiver."""
    devices = hidraw.find_docks()
    if len(devices) > 1:
        logger.warning("Multiple interfaces found. No target selected.")
    return devices[0] if len(devices) == 1 else None


def parse_dpi_list(text: str) -> list[int]:
    """Turn ``"400,800,1600"`` into numbers; ``ValueError`` if not valid."""
    values = [int(part) for part in text.replace(" ", "").split(",") if part]
    if not 1 <= len(values) <= protocol.MAX_DPI_STAGES:
        raise ValueError("give 1 to 8 DPI values")
    if not all(50 <= value <= protocol.MAX_DPI for value in values):
        raise ValueError(f"DPI must be 50 to {protocol.MAX_DPI}")
    return values


@_one_transaction(busy_result=None)
def read_settings(device: HidrawDevice) -> MouseSettings | None:
    """Read options and DPI table; ``None`` if the mouse did not answer."""
    answers = [device_info.ask_one(device, command)
               for command in (0xD3, 0xD4)]
    if any(answer.text is None for answer in answers):
        logger.warning("{}: mouse settings not read: {}", device.node,
                       "; ".join(answer.reason for answer in answers))
        return None
    options, dpi = (bytes(answer.raw[1:protocol.MIN_REPORT_LENGTH])
                    for answer in answers)
    return MouseSettings(options, dpi)


def _send_write(device: HidrawDevice, message: bytes) -> bool:
    """Send one setting write and wait until the mouse has stored it."""
    through_dock = device.product == protocol.DOCK_PRODUCT_ID
    if through_dock and dock.read_battery(device).percent is None:
        logger.warning("{}: mouse is asleep or away; move it and try "
                       "again", device.node)
        return False
    try:
        with FeatureChannel(device.node, device.product) as channel:
            channel.send(message)
    except OSError as error:
        logger.warning("{}: setting not sent: {}", device.node, error)
        return False
    time.sleep(SETTLE_SECONDS[through_dock])
    return True


@_one_transaction(busy_result=False)
def set_rate(device: HidrawDevice, hertz: int) -> bool:
    """Set the polling rate; ``True`` when read back as asked."""
    codes = {value: code for code, value in protocol.RATE_CODES.items()}
    current = read_settings(device)
    if current is None or hertz not in codes:
        return False
    message = protocol.build_options_write(current.options, codes[hertz])
    if not _send_write(device, message):
        return False
    after = read_settings(device)
    ok = after is not None and after.rate_code == codes[hertz]
    logger.info("{}: polling rate {} Hz {}", device.node, hertz,
                "set" if ok else "NOT confirmed")
    return ok


@_one_transaction(busy_result=False)
def set_dpi(device: HidrawDevice, values: list[int], active: int) -> bool:
    """Set the DPI stages and the stage in use; ``True`` when confirmed.

    Args:
        values: DPI of each stage, 1 to 8 numbers from 50 to 26000.
        active: Stage to use now, counted from 0.
    """
    current = read_settings(device)
    if current is None:
        return False
    message = protocol.build_dpi_write(current.dpi, active, values)
    if not protocol.is_approved_request(message):
        logger.error("DPI values not accepted: {} (stage {})", values,
                     active + 1)
        return False
    if not _send_write(device, message):
        return False
    after = read_settings(device)
    ok = (after is not None and after.dpi_values == values
          and after.active_stage == active)
    logger.info("{}: DPI {} (stage {}) {}", device.node, values,
                active + 1, "set" if ok else "NOT confirmed")
    return ok


@_one_transaction(busy_result=False)
def factory_reset(device: HidrawDevice) -> bool:
    """Restore the factory settings (same as "Reset" in the program)."""
    ok = _send_write(device, protocol.build_factory_reset())
    logger.info("{}: factory reset {}", device.node,
                "sent" if ok else "failed")
    return ok
