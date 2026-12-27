"""Tray icon for KDE and other desktops (needs PyQt6).

The icon shows the mouse charge in one of two looks (chosen in the
application window, see :mod:`config`):

* "number" - the percent on a colored badge;
* "battery" - a battery outline filled to the charge.

Colors: green 21..100 %, amber 11..20 %, red 1..10 %, gray when there
is no fresh value (then the last known charge or "?" is shown). Both
looks read well on light and dark panels.

The menu is short on purpose: the values, "Open application" and
"Quit". A left click on the icon also opens the application window
(:mod:`app`), where everything else lives. Battery reading uses the
same code as the ``daemon`` command and runs in a background thread,
so a slow device never freezes the desktop.

Install PyQt6 first, e.g. ``sudo apt install python3-pyqt6``.
"""

import threading
from datetime import datetime

from loguru import logger
from PyQt6.QtCore import QObject, QRectF, Qt, QTimer, pyqtSignal
from PyQt6.QtGui import (QAction, QColor, QFont, QIcon, QPainter, QPen,
                         QPixmap)
from PyQt6.QtWidgets import QApplication, QMenu, QSystemTrayIcon

from ajazz_linux import alerts, config, daemon, dock_charge, history
from ajazz_linux.app import MainWindow
from ajazz_linux.app_battery import describe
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


def _new_painter() -> tuple[QPixmap, QPainter]:
    """Return a transparent square picture and a painter for it."""
    pixmap = QPixmap(ICON_SIZE, ICON_SIZE)
    pixmap.fill(Qt.GlobalColor.transparent)
    painter = QPainter(pixmap)
    painter.setRenderHint(QPainter.RenderHint.Antialiasing)
    return pixmap, painter


def draw_icon(text: str, color: str) -> QIcon:
    """Paint a rounded badge with ``text`` (up to three characters)."""
    pixmap, painter = _new_painter()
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


def draw_battery(percent: int | None, color: str) -> QIcon:
    """Paint a battery outline filled to ``percent`` (empty if unknown).

    The outline is mid-gray so it shows on light and dark panels.
    """
    pixmap, painter = _new_painter()
    body = QRectF(4, 16, ICON_SIZE - 14, ICON_SIZE - 32)
    painter.setPen(Qt.PenStyle.NoPen)
    painter.setBrush(QColor(GRAY))
    painter.drawRect(QRectF(body.right(), 26, 6, ICON_SIZE - 52))  # tip
    painter.setBrush(QColor(color))
    level = 0 if percent is None else max(percent, 5) / 100
    painter.drawRect(body.adjusted(4, 4, -4 - (body.width() - 8)
                                   * (1 - level), -4))
    painter.setPen(QPen(QColor(GRAY), 4))
    painter.setBrush(Qt.BrushStyle.NoBrush)
    painter.drawRoundedRect(body, 4, 4)
    painter.end()
    return QIcon(pixmap)


def make_icon(main: daemon.Reading | None, style: str) -> QIcon:
    """Return the tray icon for the main value in the chosen look."""
    shown = None if main is None else (main.percent or main.last_known)
    color = badge_color(None if main is None else main.percent)
    if style == "battery":
        return draw_battery(shown, color)
    return draw_icon("?" if shown is None else str(shown), color)


class TrayApp(QObject):
    """Tray icon that refreshes battery values on a timer."""

    # Carries results from the background thread to the Qt main thread.
    readings_ready = pyqtSignal(list)

    def __init__(self, settings: daemon.DaemonSettings) -> None:
        """Create the icon, its menu and the refresh timer."""
        super().__init__()
        self._settings = settings
        self._style = config.load().icon_style
        self._schedule = daemon.ClockSchedule(settings.clock_interval)
        self._busy = threading.Lock()
        self._alerts = alerts.AlertTracker()
        self._history = history.BatteryHistory()
        self._display = daemon.charge_display(settings)
        self._readings: list[daemon.Reading] = []
        self._updated: datetime | None = None  # time of the last reading
        self._window: MainWindow | None = None
        self._icon = QSystemTrayIcon(draw_icon("…", GRAY))
        self._menu = QMenu()
        self._icon.setContextMenu(self._menu)
        self._icon.activated.connect(self._clicked)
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
            daemon.finish_round(readings, self._history, self._display,
                                self._settings.poll_interval)
        except Exception:  # keep the tray alive whatever happens
            logger.exception("Battery reading failed")
            readings = []
        finally:
            self._busy.release()
        self._updated = datetime.now()
        self.readings_ready.emit(readings)

    def _show(self, readings: list) -> None:
        """Update the icon, tooltip, menu and window with new readings."""
        self._readings = readings
        self._icon.setIcon(make_icon(pick_main(readings), self._style))
        lines = [describe(item) for item in readings] or [tr("no device")]
        if self._updated is not None:
            lines.append(tr("updated", time=f"{self._updated:%H:%M:%S}"))
        self._icon.setToolTip("AJAZZ battery\n" + "\n".join(lines))
        self._rebuild_menu(lines)
        self._notify(readings)
        if self._window is not None:
            self._window.show_readings(readings)

    def _notify(self, readings: list) -> None:
        """Show a desktop pop-up for low battery, full charge or loss."""
        for message in self._alerts.check(readings):
            logger.warning(message)
            self._icon.showMessage(
                "AJAZZ battery", message,
                QSystemTrayIcon.MessageIcon.Warning)

    def _rebuild_menu(self, lines: list[str]) -> None:
        """Fill the right-click menu: values, then the two actions."""
        self._menu.clear()
        for line in lines:
            self._menu.addAction(line).setEnabled(False)
        self._menu.addSeparator()
        for title, handler in ((tr("open app"), self.open_window),
                               (tr("quit"), QApplication.quit)):
            action = QAction(title, self._menu)
            action.triggered.connect(handler)
            self._menu.addAction(action)

    def _clicked(self, reason: QSystemTrayIcon.ActivationReason) -> None:
        """Open the application window on a left click."""
        if reason == QSystemTrayIcon.ActivationReason.Trigger:
            self.open_window()

    def open_window(self) -> None:
        """Show the application window (created on first use)."""
        if self._window is None:
            self._window = MainWindow(self._settings, self._busy,
                                      self._apply_settings)
            self._window.show_readings(self._readings)
        self._window.show()
        self._window.raise_()
        self._window.activateWindow()

    def _apply_settings(self, settings: config.Settings) -> None:
        """Use settings changed in the window right away."""
        self._style = settings.icon_style
        self._settings.aula_l99 = settings.aula_l99
        self._icon.setIcon(make_icon(pick_main(self._readings), self._style))
        if self._settings.block_charge_display:
            return
        if settings.dock_charge and self._display is None:
            self._display = dock_charge.ChargeDisplay()
        elif not settings.dock_charge and self._display is not None:
            display, self._display = self._display, None
            threading.Thread(target=self._stop_display, args=(display,),
                             daemon=True).start()

    def _stop_display(self, display) -> None:
        """Background thread: bring back the dock clock if we changed it."""
        with self._busy:
            display.stop()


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
