"""Background loop: watch battery levels and keep the dock clock right.

Every polling interval the loop:

1. finds the dock (it may be plugged in or out at any moment);
2. sets the dock clock when the dock has just appeared, and again
   after each clock interval (5 minutes by default);
3. reads the mouse battery through the dock and over Bluetooth,
   and writes the results to the log.
"""

import signal
import time
from dataclasses import dataclass, field

from loguru import logger

from ajazz_linux import bluetooth, dock, hidraw


@dataclass
class DaemonSettings:
    """User choices for the background loop.

    Attributes:
        poll_interval: Seconds between battery checks.
        clock_interval: Seconds between clock updates.
        sync_clock: Set to ``False`` to never touch the dock clock.
        bluetooth_name: Name filter for Bluetooth devices, or ``None``
            to skip Bluetooth entirely.
    """

    poll_interval: float = 60.0
    clock_interval: float = 300.0
    sync_clock: bool = True
    bluetooth_name: str | None = None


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


def _check_docks(settings: DaemonSettings, schedule: ClockSchedule) -> None:
    """Run one round of clock sync and battery reading for every dock."""
    docks = hidraw.find_docks()
    schedule.forget_missing({str(d.node) for d in docks})
    if not docks:
        logger.info("Dock not found")
    for device in docks:
        now = time.time()
        if settings.sync_clock and schedule.is_due(str(device.node), now):
            dock.sync_clock(device)
            schedule.mark_done(str(device.node), now)
        result = dock.read_battery(device)
        if result.percent is None:
            logger.info("{}: battery unknown ({})", device.node, result.reason)
        else:
            logger.info("{}: battery {}%", device.node, result.percent)


def _check_bluetooth(name_filter: str) -> None:
    """Log battery levels of matching Bluetooth devices."""
    for item in bluetooth.read_batteries(name_filter):
        logger.info("Bluetooth {}: battery {}%", item.name, item.percent)


def run(settings: DaemonSettings) -> None:
    """Repeat the checks forever; stop with Ctrl+C or ``systemctl stop``."""
    # systemd stops services with SIGTERM; treat it like Ctrl+C so the
    # loop ends cleanly and the last log lines are written.
    signal.signal(signal.SIGTERM, signal.default_int_handler)
    schedule = ClockSchedule(settings.clock_interval)
    logger.info("Started: battery every {}s", settings.poll_interval)
    try:
        while True:
            _check_docks(settings, schedule)
            if settings.bluetooth_name is not None:
                _check_bluetooth(settings.bluetooth_name)
            time.sleep(settings.poll_interval)
    except KeyboardInterrupt:
        logger.info("Stopped")
