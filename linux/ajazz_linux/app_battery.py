"""Battery tab of the application window.

Shows every battery value with a guess of the time left, a chart of
the charge over the last 7 days (from the history file) and the
settings: low charge on the dock screen and the tray icon look.
"""

from datetime import datetime, timedelta
from typing import Callable

from PyQt6.QtCore import QPointF, QRectF, Qt
from PyQt6.QtGui import QColor, QPainter, QPen
from PyQt6.QtWidgets import (QCheckBox, QComboBox, QFormLayout, QGroupBox,
                             QHBoxLayout, QLabel, QPushButton, QVBoxLayout,
                             QWidget)

from ajazz_linux import battery_stats, config, daemon, dock, screen
from ajazz_linux.i18n import tr

# Line colors for the chart, one per device (repeated if needed).
LINE_COLORS = ("#2e9e44", "#3070d0", "#d08020", "#a040c0")
CHART_DAYS = 7


def describe(item: daemon.Reading) -> str:
    """One line for a value, e.g. "Bluetooth AJ159 APEX: 100%"."""
    if item.percent is not None:
        return f"{item.label}: {item.percent}%"
    if item.last_known is not None:
        return f"{item.label}: {tr('asleep', percent=item.last_known)}"
    return f"{item.label}: {tr(item.detail or 'unknown')}"


def describe_with_time_left(item: daemon.Reading,
                            points: list[battery_stats.Point]) -> str:
    """Like :func:`describe`, plus the time-left guess when there is one."""
    text = describe(item)
    hours = battery_stats.time_left(points, item.label)
    if item.percent is not None and hours is not None:
        text += f" ({tr('time left', hours=round(hours))})"
    return text


class ChargeChart(QWidget):
    """Line chart of the charge (0-100%) over the last 7 days."""

    def __init__(self) -> None:
        """Start empty; call :meth:`set_points` to fill it."""
        super().__init__()
        self.setMinimumHeight(200)
        self._points: list[battery_stats.Point] = []
        self._end = datetime.now()

    def set_points(self, points: list[battery_stats.Point]) -> None:
        """Show ``points`` (any devices) and redraw."""
        self._end = datetime.now()
        self._points = battery_stats.last_week(points, self._end)
        self.update()

    def paintEvent(self, _event) -> None:  # noqa: N802 (Qt name)
        """Draw the frame, the day lines and one line per device."""
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        devices = sorted({point.device for point in self._points})
        line = self.fontMetrics().height() + 3
        count = min(len(devices), 3)
        margin = self.fontMetrics().horizontalAdvance("100%") + 8
        area = QRectF(self.rect()).adjusted(
            margin, 10 + count * line, -10, -line - 8)
        if area.height() <= 0 or area.width() <= 0:
            painter.end()
            return
        self._draw_grid(painter, area)
        if not devices:
            painter.drawText(area, Qt.AlignmentFlag.AlignCenter,
                             tr("no history"))
        for index, device in enumerate(devices):
            color = QColor(LINE_COLORS[index % len(LINE_COLORS)])
            own = [p for p in self._points if p.device == device]
            self._draw_line(painter, area, own, color)
            if index < count:
                label = device
                if index == count - 1 and len(devices) > count:
                    label += f" (+{len(devices) - count})"
                shown = self.fontMetrics().elidedText(
                    label, Qt.TextElideMode.ElideRight, int(area.width()))
                painter.setPen(self.palette().text().color())
                y = (index + 1) * line
                painter.drawText(QPointF(area.left(), y), shown)
                painter.setPen(QPen(color, 3))
                painter.drawLine(8, y - 4, margin - 8, y - 4)
        painter.end()

    def _draw_grid(self, painter: QPainter, area: QRectF) -> None:
        """Draw the frame, 0/50/100% marks and one line per day."""
        painter.setPen(QPen(self.palette().mid().color()))
        painter.drawRect(area)
        for percent in (0, 50, 100):
            y = area.bottom() - area.height() * percent / 100
            painter.drawLine(QPointF(area.left(), y), QPointF(area.right(), y))
            painter.save()
            painter.setPen(self.palette().text().color())
            painter.drawText(QPointF(2, y + 4), f"{percent}%")
            painter.restore()
        for day in range(1, CHART_DAYS):
            x = area.left() + area.width() * day / CHART_DAYS
            painter.drawLine(QPointF(x, area.top()), QPointF(x, area.bottom()))
            date = self._end - timedelta(days=CHART_DAYS - day)
            painter.save()
            painter.setPen(self.palette().text().color())
            painter.drawText(QPointF(x - 15, area.bottom() + 17),
                             date.strftime("%d.%m"))
            painter.restore()

    def _draw_line(self, painter: QPainter, area: QRectF,
                   points: list[battery_stats.Point], color: QColor) -> None:
        """Draw one device's charge as a connected line."""
        start = self._end - timedelta(days=CHART_DAYS)
        span = timedelta(days=CHART_DAYS).total_seconds()
        painter.setPen(QPen(color, 2))
        corners = [QPointF(
            area.left() + area.width() * (p.time - start).total_seconds()
            / span,
            area.bottom() - area.height() * p.percent / 100) for p in points]
        for left, right in zip(corners, corners[1:]):
            painter.drawLine(left, right)
        for corner in corners[-1:]:  # mark the newest value
            painter.drawEllipse(corner, 3, 3)


class BatteryTab(QWidget):
    """Values, chart, refresh buttons and settings."""

    def __init__(self, background, poll: daemon.DaemonSettings,
                 settings: config.Settings,
                 on_change: Callable[[], None]) -> None:
        """Build the tab; ``on_change`` runs after a setting changed."""
        super().__init__()
        self._background = background
        self._poll = poll
        self._settings = settings
        self._on_change = on_change
        self._values = QLabel(tr("no device"))
        self._chart = ChargeChart()
        layout = QVBoxLayout(self)
        layout.addWidget(self._values)
        layout.addWidget(QLabel(tr("chart title")))
        layout.addWidget(self._chart, stretch=1)
        layout.addLayout(self._buttons())
        layout.addWidget(self._settings_box())
        self._chart.set_points(battery_stats.read_history())

    def _buttons(self) -> QHBoxLayout:
        """Return the "Refresh now" and "Sync dock clock now" buttons."""
        row = QHBoxLayout()
        for title, handler in ((tr("refresh"), self.refresh),
                               (tr("sync clock"), self._sync_clock)):
            button = QPushButton(title)
            button.clicked.connect(handler)
            row.addWidget(button)
        return row

    def _settings_box(self) -> QGroupBox:
        """Return the group with the settings."""
        box = QGroupBox()
        form = QFormLayout(box)
        charge = QCheckBox(tr("setting dock charge"))
        charge.setChecked(self._settings.dock_charge)
        charge.toggled.connect(self._set_dock_charge)
        keyboard = QCheckBox(tr("setting aula l99"))
        keyboard.setChecked(self._poll.aula_l99)
        keyboard.toggled.connect(self._set_aula_l99)
        style = QComboBox()
        for name in config.ICON_STYLES:
            style.addItem(tr(f"icon {name}"), name)
        style.setCurrentIndex(
            config.ICON_STYLES.index(self._settings.icon_style))
        style.currentIndexChanged.connect(
            lambda index: self._set_icon_style(style.itemData(index)))
        form.addRow(charge)
        form.addRow(keyboard)
        form.addRow(tr("setting icon"), style)
        return box

    def _set_dock_charge(self, enabled: bool) -> None:
        """Store the "low charge on the dock" choice."""
        self._settings.dock_charge = enabled
        self._on_change()

    def _set_aula_l99(self, enabled: bool) -> None:
        """Store the "also read the AULA L99" choice and use it now."""
        self._settings.aula_l99 = enabled
        self._poll.aula_l99 = enabled
        self._on_change()

    def _set_icon_style(self, style: str) -> None:
        """Store the tray icon look."""
        self._settings.icon_style = style
        self._on_change()

    def refresh(self) -> None:
        """Read every battery value now (in the background)."""
        self._background.run(
            lambda: daemon.poll_once(self._poll, daemon.ClockSchedule(0)),
            self.show_readings)

    def show_readings(self, readings: list[daemon.Reading] | None) -> None:
        """Show values with the time left, and redraw the chart."""
        points = battery_stats.read_history()
        lines = [describe_with_time_left(item, points)
                 for item in readings or []]
        self._values.setText("\n".join(lines) or tr("no device"))
        self._chart.set_points(points)

    def _sync_clock(self) -> None:
        """Set the clock on every dock now (in the background)."""
        self._background.run(
            lambda: [dock.sync_clock(device)
                     for device in screen.screen_docks()])
