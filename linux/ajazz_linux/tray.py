"""Tray icon for KDE and other desktops (needs PyQt6).

The icon shows the mouse charge as a number on a colored badge:

* green - 21..100 %      * amber - 11..20 %      * red - 1..10 %
* gray  - no fresh value (the number is the last known charge, or "?")

Right-click menu: every battery value with its source, "Refresh now",
"Sync dock clock now" and "Quit". Battery reading uses the same code as
the ``daemon`` command (:func:`ajazz_linux.daemon.poll_once`) and runs
in a background thread, so a slow device never freezes the desktop.

Install PyQt6 first, e.g. ``sudo apt install python3-pyqt6``.
"""

import threading
from datetime import datetime

from loguru import logger
from PyQt6.QtCore import QObject, QRectF, Qt, QTimer, pyqtSignal
from PyQt6.QtGui import QAction, QColor, QFont, QIcon, QPainter, QPixmap
from PyQt6.QtWidgets import QApplication, QMenu, QSystemTrayIcon

from ajazz_linux import alerts, daemon, dock, hidraw, history
from ajazz_linux.i18n import tr

ICON_SIZE = 64
GREEN, AMBER, RED, GRAY = "#2e9e44", "#e0a000", "#d03030", "#808080"


def badge_color(percent: int | None) -> str:
    """Pick the badge color for a fresh charge level (gray if unknown)."""
    if percent is None:
        return GRAY
    if percent <= 10:
        return RED
    if percent <= 20:
        return AMBER
    return GREEN


def pick_main(readings: list[daemon.Reading]) -> daemon.Reading | None:
    """Choose the value shown on the icon: first fresh one, else first."""
    fresh = [item for item in readings if item.percent is not None]
    return (fresh or readings or [None])[0]


def describe(item: daemon.Reading) -> str:
    """One menu or tooltip line, e.g. "Bluetooth AJ159 APEX: 100%"."""
    if item.percent is not None:
        return f"{item.label}: {item.percent}%"
    if item.last_known is not None:
        return f"{item.label}: {tr('asleep', percent=item.last_known)}"
    return f"{item.label}: {tr(item.detail or 'unknown')}"


def draw_icon(text: str, color: str) -> QIcon:
    """Paint a rounded badge with ``text`` (up to three characters)."""
    pixmap = QPixmap(ICON_SIZE, ICON_SIZE)
    pixmap.fill(Qt.GlobalColor.transparent)
    painter = QPainter(pixmap)
    painter.setRenderHint(QPainter.RenderHint.Antialiasing)
    painter.setBrush(QColor(color))
    painter.setPen(Qt.PenStyle.NoPen)
    painter.drawRoundedRect(QRectF(2, 2, ICON_SIZE - 4, ICON_SIZE - 4), 12, 12)
    font = QFont()
    font.setBold(True)
    font.setPixelSize(30 if len(text) < 3 else 24)
    painter.setFont(font)
    painter.setPen(QColor("white"))
    painter.drawText(pixmap.rect(), Qt.AlignmentFlag.AlignCenter, text)
    painter.end()
    return QIcon(pixmap)


class TrayApp(QObject):
    """Tray icon that refreshes battery values on a timer."""

    # Carries results from the background thread to the Qt main thread.
    readings_ready = pyqtSignal(list)

    def __init__(self, settings: daemon.DaemonSettings) -> None:
        """Create the icon, its menu and the refresh timer."""
        super().__init__()
        self._settings = settings
        self._schedule = daemon.ClockSchedule(settings.clock_interval)
        self._busy = threading.Lock()
        self._alerts = alerts.AlertTracker()
        self._history = history.BatteryHistory()
        self._display = daemon.charge_display(settings)
        self._updated: datetime | None = None  # time of the last reading
        self._icon = QSystemTrayIcon(draw_icon("…", GRAY))
        self._menu = QMenu()
        self._icon.setContextMenu(self._menu)
        self.readings_ready.connect(self._show)
        self._timer = QTimer(self)
        self._timer.timeout.connect(self.refresh)
        self._timer.start(int(settings.poll_interval * 1000))
        self._show([])
        self._icon.show()
        self.refresh()

    def refresh(self) -> None:
        """Start one background reading unless one is already running."""
        if not self._busy.acquire(blocking=False):
            return
        threading.Thread(target=self._poll, daemon=True).start()

    def _poll(self) -> None:
        """Background thread: read all values and hand them to the UI."""
        try:
            readings = daemon.poll_once(self._settings, self._schedule)
            daemon.finish_round(readings, self._history, self._display)
        except Exception:  # keep the tray alive whatever happens
            logger.exception("Battery reading failed")
            readings = []
        finally:
            self._busy.release()
        self._updated = datetime.now()
        self.readings_ready.emit(readings)

    def _show(self, readings: list) -> None:
        """Update the icon, tooltip and menu with new readings."""
        main = pick_main(readings)
        if main is None:
            self._icon.setIcon(draw_icon("?", GRAY))
        else:
            shown = main.percent or main.last_known
            text = "?" if shown is None else str(shown)
            self._icon.setIcon(draw_icon(text, badge_color(main.percent)))
        lines = [describe(item) for item in readings] or [tr("no device")]
        if self._updated is not None:
            lines.append(tr("updated", time=f"{self._updated:%H:%M:%S}"))
        self._icon.setToolTip("AJAZZ battery\n" + "\n".join(lines))
        self._rebuild_menu(lines)
        self._notify(readings)

    def _notify(self, readings: list) -> None:
        """Show a desktop pop-up for low battery or a lost connection."""
        for message in self._alerts.check(readings):
            logger.warning(message)
            self._icon.showMessage(
                "AJAZZ battery", message,
                QSystemTrayIcon.MessageIcon.Warning)

    def _rebuild_menu(self, lines: list[str]) -> None:
        """Fill the right-click menu: values first, then actions."""
        self._menu.clear()
        for line in lines:
            self._menu.addAction(line).setEnabled(False)
        self._menu.addSeparator()
        self._add_action(tr("refresh"), self.refresh)
        self._add_action(tr("sync clock"), self._sync_clock)
        self._add_action(tr("quit"), QApplication.quit)

    def _add_action(self, title: str, handler) -> None:
        """Add one clickable menu entry."""
        action = QAction(title, self._menu)
        action.triggered.connect(handler)
        self._menu.addAction(action)

    def _sync_clock(self) -> None:
        """Set the clock on every dock right away (in the background)."""
        threading.Thread(target=self._sync_worker, daemon=True).start()

    def _sync_worker(self) -> None:
        """Background thread: wait for any reading, then set the clock."""
        with self._busy:
            for device in hidraw.find_docks():
                dock.sync_clock(device)


def run(settings: daemon.DaemonSettings) -> int:
    """Start the tray icon; returns the exit code when the user quits."""
    app = QApplication(["ajazz-linux"])
    # Naming the app avoids Qt's "QSettings::value: Empty key" warning.
    app.setApplicationName("ajazz-linux")
    app.setDesktopFileName("ajazz-linux-tray")
    app.setQuitOnLastWindowClosed(False)
    if not QSystemTrayIcon.isSystemTrayAvailable():
        logger.error("No system tray found on this desktop")
        return 1
    tray = TrayApp(settings)  # keep a reference while the app runs
    logger.info("Tray started: battery every {}s", settings.poll_interval)
    code = app.exec()
    del tray
    return code
