"""Background loop: watch battery levels and keep the dock clock right.

Every polling interval the loop:

1. finds the dock (it may be plugged in or out at any moment);
2. sets the dock clock when the dock has just appeared, and again
   after each clock interval (5 minutes by default);
3. reads the mouse battery through the dock and over Bluetooth (and,
   when turned on, the AULA L99 keyboard through its dongle), writes
   the results to the log and saves charge changes to the history
   file (see :mod:`history`);
4. logs a warning for low battery or a lost connection
   (see :mod:`alerts`) and keeps the latest values in a small file
   for desktop widgets (see :func:`history.write_state`);
5. shows a low charge on the dock screen unless turned off with
   ``--no-dock-charge`` (see :mod:`dock_charge`).

:func:`poll_once` does one such round and is also used by the tray icon.
"""

import signal
import time
from dataclasses import dataclass, field

from loguru import logger

from ajazz_linux import (alerts, aula_l99, bluetooth, dock, dock_charge,
                         hidraw, history, protocol)


@dataclass
class DaemonSettings:
    """User choices for the background loop.

    Attributes:
        poll_interval: Seconds between battery checks.
        clock_interval: Seconds between clock updates.
        sync_clock: Set to ``False`` to never touch the dock clock.
        bluetooth_name: Name filter for Bluetooth devices, or ``None``
            to skip Bluetooth entirely.
        dock_charge: Set to ``False`` to never show a low charge on the
            dock screen.
        block_charge_display: ``True`` when ``--no-dock-charge`` was
            given; the low charge screen then stays off for the whole
            run, even if the setting is turned on in the window.
        aula_l99: Set to ``True`` to also read the AULA L99 keyboard
            through its 2.4 GHz dongle (off by default, because other
            keyboards share its USB IDs).
    """

    poll_interval: float = 60.0
    clock_interval: float = 300.0
    sync_clock: bool = True
    bluetooth_name: str | None = None
    dock_charge: bool = True
    block_charge_display: bool = False
    aula_l99: bool = False


@dataclass
class ClockSchedule:
    """Decide when the dock clock needs an update.

    The clock is updated right after the dock appears and then every
    ``interval`` seconds. A backwards jump of the system clock also
    triggers an update, so the dock never keeps a wrong time for long.
    """

    interval: float
    _last_sync: dict = field(default_factory=dict)

    def is_due(self, node: str, now: float) -> bool:
        """Return ``True`` when ``node`` should get a clock update now."""
        last = self._last_sync.get(node)
        return last is None or now < last or now - last >= self.interval

    def mark_done(self, node: str, now: float) -> None:
        """Remember the attempt (even a failed one, to avoid log spam)."""
        self._last_sync[node] = now

    def forget_missing(self, present: set[str]) -> None:
        """Drop unplugged docks so they get a fresh update on return."""
        for node in set(self._last_sync) - present:
            del self._last_sync[node]


@dataclass(frozen=True)
class Reading:
    """One battery value prepared for display (log line or tray menu).

    Attributes:
        label: Where the value comes from, e.g. "2.4 GHz /dev/hidraw3"
            or "Bluetooth AJ159 APEX".
        percent: Fresh charge level, or ``None`` when unknown.
        detail: Short explanation (why the value is unknown, etc.).
        last_known: Older charge remembered by the dock while the mouse
            sleeps, or ``None``.
        dock: The 2.4 GHz dock the value was read through, or ``None``
            (cable, Bluetooth). Needed to draw on the dock screen.
    """

    label: str
    percent: int | None
    detail: str = ""
    last_known: int | None = None
    dock: hidraw.HidrawDevice | None = None

    def to_dict(self) -> dict:
        """Return the shown fields (without the dock device) for JSON."""
        return {"label": self.label, "percent": self.percent,
                "detail": self.detail, "last_known": self.last_known}


def _read_docks(settings: DaemonSettings,
                schedule: ClockSchedule) -> list[Reading]:
    """Sync the clock when due and read the battery of every dock."""
    docks = hidraw.find_docks()
    schedule.forget_missing({str(d.node) for d in docks})
    readings = []
    for device in docks:
        now = time.time()
        is_dock = device.product == protocol.DOCK_PRODUCT_ID
        if (is_dock and settings.sync_clock
                and schedule.is_due(str(device.node), now)):
            dock.sync_clock(device)
            schedule.mark_done(str(device.node), now)
        result = dock.read_battery(device)
        name = protocol.PRODUCT_IDS[device.product]
        readings.append(Reading(f"{name} {device.node}", result.percent,
                                result.reason, result.last_known,
                                device if is_dock else None))
    return readings


def _read_keyboards() -> list[Reading]:
    """Read the AULA L99 through every dongle found."""
    readings = []
    for device in aula_l99.find_dongles():
        result = aula_l99.read_battery(device)
        readings.append(Reading(f"{aula_l99.LABEL} {device.node}",
                                result.percent, result.reason))
    return readings


def poll_once(settings: DaemonSettings,
              schedule: ClockSchedule) -> list[Reading]:
    """Collect every battery value once.

    Order: docks and mouse cables, then Bluetooth, then the L99
    keyboard (when turned on). Used by both the background loop and
    the tray icon, so the two always behave the same way.
    """
    readings = _read_docks(settings, schedule)
    if settings.bluetooth_name is not None:
        for item in bluetooth.read_batteries(settings.bluetooth_name):
            detail = "BlueZ" if item.percent is not None else "not connected"
            readings.append(Reading(f"Bluetooth {item.name}", item.percent,
                                    detail))
    if settings.aula_l99:
        readings.extend(_read_keyboards())
    return readings


def log_readings(readings: list[Reading]) -> None:
    """Write one log line per reading, or a note when nothing is found."""
    if not readings:
        logger.info("No dock, Bluetooth or keyboard device found")
    for item in readings:
        if item.percent is None:
            logger.info("{}: battery unknown ({})", item.label, item.detail)
        else:
            logger.info("{}: battery {}%", item.label, item.percent)


def finish_round(readings: list[Reading], saved: history.BatteryHistory,
                 display: dock_charge.ChargeDisplay | None,
                 poll_interval: float) -> None:
    """Log one round, save charge changes and update the dock screen.

    Used by the daemon and the tray. ``display`` is ``None`` when the
    user turned off the charge on the dock screen. ``poll_interval``
    tells widgets how long the values stay current.
    """
    log_readings(readings)
    saved.record(readings)
    history.write_state(readings, poll_interval=poll_interval)
    if display is not None:
        display.update(readings)


def charge_display(
        settings: DaemonSettings) -> dock_charge.ChargeDisplay | None:
    """Return a dock screen helper if ``settings`` ask for one."""
    return dock_charge.ChargeDisplay() if settings.dock_charge else None


def run(settings: DaemonSettings) -> None:
    """Repeat the checks forever; stop with Ctrl+C or ``systemctl stop``."""
    # systemd stops services with SIGTERM; treat it like Ctrl+C so the
    # loop ends cleanly and the last log lines are written.
    signal.signal(signal.SIGTERM, signal.default_int_handler)
    schedule = ClockSchedule(settings.clock_interval)
    tracker = alerts.AlertTracker()
    saved = history.BatteryHistory()
    display = charge_display(settings)
    logger.info("Started: battery every {}s", settings.poll_interval)
    try:
        while True:
            readings = poll_once(settings, schedule)
            finish_round(readings, saved, display, settings.poll_interval)
            for message in tracker.check(readings):
                logger.warning(message)
            time.sleep(settings.poll_interval)
    except KeyboardInterrupt:
        logger.info("Stopped")
