"""Dock screen tab of the application window.

What it can put on the 128 x 128 dock screen:

* any short text in a chosen color, kept or shown for some seconds;
* a picture file (shrunk to fit);
* the computer load (processor, memory, temperature), once or every
  minute;
* a pomodoro timer: the minutes left, updated every minute, then
  "DONE";
* "back to date and time" (the official "Clear Screen").

Every upload shows a short progress bar on the dock, so nothing here
is updated more often than once a minute. The dock shows a picture
only while the mouse is active over 2.4 GHz.
"""

from PyQt6.QtCore import QTimer
from PyQt6.QtGui import QColor
from PyQt6.QtWidgets import (QCheckBox, QColorDialog, QFileDialog,
                             QFormLayout, QHBoxLayout, QLabel, QLineEdit,
                             QPushButton, QSpinBox, QVBoxLayout, QWidget)

from ajazz_linux import screen, system_stats
from ajazz_linux.i18n import tr

MINUTE_MS = 60 * 1000
BLACK = "000000"
POMODORO_COLOR, DONE_COLOR = "FFC000", "FF2020"


def text_messages(text: str, color: str, scale: int = 3) -> list[bytes]:
    """Return the upload for ``text``, centered, shrunk to fit if long.

    Raises:
        ValueError: For characters the dock font does not have.
    """
    for size in range(scale, 0, -1):
        width, height, pixels = screen.render_text(text, size, color, BLACK)
        if max(width, height) <= 128:
            return screen.build_centered(width, height, pixels)
    raise ValueError("text is too long for the screen")


class DockTab(QWidget):
    """Buttons and fields that draw on the dock screen."""

    def __init__(self, background) -> None:
        """Build the tab; ``background`` runs the device work."""
        super().__init__()
        self._background = background
        self._color = "00FF00"
        self._status = QLabel()
        self._stats_timer = QTimer(self)
        self._stats_timer.timeout.connect(self._show_stats)
        self._pomodoro_timer = QTimer(self)
        self._pomodoro_timer.timeout.connect(self._pomodoro_tick)
        self._minutes_left = 0
        layout = QVBoxLayout(self)
        hint = QLabel(tr("dock hint"))
        hint.setWordWrap(True)
        layout.addWidget(hint)
        layout.addLayout(self._text_form())
        layout.addLayout(self._extras())
        layout.addStretch(1)
        layout.addWidget(self._status)

    def _text_form(self) -> QFormLayout:
        """Return the text field, color, seconds and "Show text"."""
        self._text = QLineEdit("HELLO")
        self._seconds = QSpinBox()
        self._seconds.setRange(0, 3600)
        color = QPushButton(tr("dock color"))
        color.clicked.connect(self._pick_color)
        send = QPushButton(tr("dock show text"))
        send.clicked.connect(self._show_text)
        form = QFormLayout()
        form.addRow(tr("dock text"), self._text)
        form.addRow(color)
        form.addRow(tr("dock seconds"), self._seconds)
        form.addRow(send)
        return form

    def _extras(self) -> QVBoxLayout:
        """Return picture, computer load, pomodoro and clock controls."""
        picture = QPushButton(tr("dock picture"))
        picture.clicked.connect(self._show_picture)
        stats = QPushButton(tr("dock stats"))
        stats.clicked.connect(self._show_stats)
        repeat = QCheckBox(tr("dock stats repeat"))
        repeat.toggled.connect(self._repeat_stats)
        clock = QPushButton(tr("dock clock"))
        clock.clicked.connect(self._back_to_clock)
        column = QVBoxLayout()
        column.addWidget(picture)
        row = QHBoxLayout()
        row.addWidget(stats)
        row.addWidget(repeat)
        column.addLayout(row)
        column.addLayout(self._pomodoro_row())
        column.addWidget(clock)
        return column

    def _pomodoro_row(self) -> QHBoxLayout:
        """Return the pomodoro minutes and its start/stop button."""
        self._pomodoro_minutes = QSpinBox()
        self._pomodoro_minutes.setRange(1, 99)
        self._pomodoro_minutes.setValue(25)
        self._pomodoro_button = QPushButton(tr("start"))
        self._pomodoro_button.clicked.connect(self._toggle_pomodoro)
        row = QHBoxLayout()
        row.addWidget(QLabel(tr("dock pomodoro")))
        row.addWidget(self._pomodoro_minutes)
        row.addWidget(self._pomodoro_button)
        return row

    def _send(self, make_messages) -> None:
        """Build the upload and send it to every dock in the background."""
        self._status.setText(tr("working"))
        self._background.run(
            lambda: screen.show_everywhere(make_messages()), self._report)

    def _back_to_clock(self) -> None:
        """Stop the repeating screens and bring back date and time."""
        self._stats_timer.stop()
        self._status.setText(tr("working"))
        self._background.run(screen.clock_everywhere, self._report)

    def _report(self, ok) -> None:
        """Show whether the last action worked."""
        self._status.setText(tr("sent") if ok else tr("send failed"))

    def _pick_color(self) -> None:
        """Let the user choose the text color."""
        chosen = QColorDialog.getColor(QColor(f"#{self._color}"), self)
        if chosen.isValid():
            self._color = chosen.name()[1:].upper()

    def _show_text(self) -> None:
        """Send the typed text; bring the clock back later if asked."""
        try:
            messages = text_messages(self._text.text(), self._color)
        except ValueError as error:
            self._status.setText(str(error))
            return
        self._send(lambda: messages)
        if self._seconds.value():
            QTimer.singleShot(self._seconds.value() * 1000,
                              self._back_to_clock)

    def _show_picture(self) -> None:
        """Ask for a picture file and send it."""
        path, _ = QFileDialog.getOpenFileName(
            self, tr("dock picture"), "",
            "Images (*.png *.jpg *.jpeg *.bmp *.gif)")
        if path:
            from ajazz_linux import image
            self._send(lambda: screen.build_centered(
                *image.load_picture(path)))

    def _show_stats(self) -> None:
        """Send the computer load once."""
        self._send(lambda: text_messages(system_stats.stats_text(),
                                         self._color, scale=2))

    def _repeat_stats(self, enabled: bool) -> None:
        """Send the computer load every minute, or stop and show the clock."""
        if enabled:
            self._show_stats()
            self._stats_timer.start(MINUTE_MS)
        else:
            self._back_to_clock()

    def _toggle_pomodoro(self) -> None:
        """Start the timer, or stop it and bring back the clock."""
        if self._pomodoro_timer.isActive():
            self._pomodoro_timer.stop()
            self._pomodoro_button.setText(tr("start"))
            self._back_to_clock()
            return
        self._minutes_left = self._pomodoro_minutes.value() + 1
        self._pomodoro_button.setText(tr("stop"))
        self._pomodoro_timer.start(MINUTE_MS)
        self._pomodoro_tick()

    def _pomodoro_tick(self) -> None:
        """Show the minutes left; at the end show "DONE" for a minute."""
        self._minutes_left -= 1
        if self._minutes_left > 0:
            text = f"{self._minutes_left} MIN"
            self._send(lambda: text_messages(text, POMODORO_COLOR))
            return
        self._pomodoro_timer.stop()
        self._pomodoro_button.setText(tr("start"))
        self._send(lambda: text_messages("DONE", DONE_COLOR))
        QTimer.singleShot(MINUTE_MS, self._back_to_clock)
