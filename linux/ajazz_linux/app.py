"""Application window: battery, dock screen and mouse in one place.

Open it from the tray menu ("Open application"), by clicking the tray
icon, or with ``ajazz-linux app``. The tray menu stays short on
purpose; everything else lives here, on three tabs:

* Battery - current values, a guess of the time left, a chart of the
  last 7 days and the settings (see :mod:`app_battery`);
* Dock screen - text, pictures, computer load, a pomodoro timer and
  "back to date and time" (see :mod:`app_dock`);
* Mouse - read-only mouse information (see :mod:`app_mouse`).

Talking to a device can take a few seconds, so it always runs in a
background thread (:class:`Background`); the window never freezes.
"""

from __future__ import annotations

import dataclasses
import threading
from typing import Callable

from loguru import logger
from PyQt6.QtCore import QObject, QTimer, pyqtSignal
from PyQt6.QtWidgets import QApplication, QMainWindow, QTabWidget

from ajazz_linux import config, daemon
from ajazz_linux.app_battery import BatteryTab
from ajazz_linux.app_dock import DockTab
from ajazz_linux.app_mouse import MouseTab
from ajazz_linux.i18n import tr

# Seconds between battery readings when the window runs on its own.
STANDALONE_POLL_SECONDS = 60


class Background(QObject):
    """Run slow device work in a thread, then hand the result back.

    ``lock`` is shared with the tray, so the window and the tray never
    talk to the dock at the same moment.
    """

    # Carries (callback, result) back to the window's thread.
    _finished = pyqtSignal(object, object)

    def __init__(self, lock: threading.Lock) -> None:
        """Remember the shared lock."""
        super().__init__()
        self._lock = lock
        self._finished.connect(lambda callback, result: callback(result))

    def run(self, work: Callable[[], object],
            callback: Callable[[object], None] | None = None) -> None:
        """Start ``work()`` in a thread; pass its result to ``callback``."""
        def target() -> None:
            with self._lock:
                try:
                    result = work()
                except Exception:  # keep the window alive whatever happens
                    logger.exception("Background work failed")
                    result = None
            if callback is not None:
                self._finished.emit(callback, result)

        threading.Thread(target=target, daemon=True).start()


class MainWindow(QMainWindow):
    """The application window with its three tabs."""

    def __init__(self, poll_settings: daemon.DaemonSettings,
                 lock: threading.Lock | None = None,
                 on_settings: Callable[[config.Settings], None] | None = None
                 ) -> None:
        """Build the tabs.

        Args:
            poll_settings: How to read the battery (Bluetooth name etc.).
                The window itself never sets the clock.
            lock: Lock shared with the tray (a new one if ``None``).
            on_settings: Called after the user changed a setting.
        """
        super().__init__()
        self.setWindowTitle("AJAZZ")
        self.resize(620, 560)
        self.settings = config.load()
        self._on_settings = on_settings
        background = Background(lock or threading.Lock())
        poll = dataclasses.replace(poll_settings, sync_clock=False)
        self.battery = BatteryTab(background, poll, self.settings,
                                  self._settings_changed)
        tabs = QTabWidget()
        tabs.addTab(self.battery, tr("tab battery"))
        tabs.addTab(DockTab(background), tr("tab dock"))
        tabs.addTab(MouseTab(background), tr("tab mouse"))
        self.setCentralWidget(tabs)

    def show_readings(self, readings: list[daemon.Reading]) -> None:
        """Show new battery values (the tray calls this after each read)."""
        self.battery.show_readings(readings)

    def _settings_changed(self) -> None:
        """Save the settings and tell the tray about them."""
        config.save(self.settings)
        if self._on_settings is not None:
            self._on_settings(self.settings)


def run(settings: daemon.DaemonSettings) -> int:
    """Open the window on its own (without the tray); returns exit code."""
    app = QApplication(["ajazz-linux"])
    app.setApplicationName("ajazz-linux")
    app.setDesktopFileName("ajazz-linux")
    window = MainWindow(settings)
    timer = QTimer()
    timer.timeout.connect(window.battery.refresh)
    timer.start(STANDALONE_POLL_SECONDS * 1000)
    window.battery.refresh()
    window.show()
    return app.exec()
