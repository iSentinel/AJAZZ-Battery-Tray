"""Mouse tab of the application window.

* "Read mouse information" shows identity, firmware, options and the
  DPI table (the same as ``ajazz-linux info``); reading changes
  nothing.
* Below it the user can change the polling rate and the DPI stages,
  or restore the factory settings (see :mod:`mouse_settings`). Every
  change asks for confirmation first. Rate and DPI are read back.
  Reset reports only whether the request was sent.
"""

from PyQt6.QtGui import QFontDatabase
from PyQt6.QtWidgets import (QComboBox, QFormLayout, QGroupBox, QHBoxLayout,
                             QLabel, QLineEdit, QMessageBox, QPlainTextEdit,
                             QPushButton, QSpinBox, QVBoxLayout, QWidget)

from ajazz_linux import device_info, hidraw, mouse_settings, protocol
from ajazz_linux.i18n import tr


def info_text() -> str:
    """Read every device and return the answers as plain lines."""
    lines = []
    for device in hidraw.find_docks():
        name = protocol.PRODUCT_IDS[device.product]
        lines.append(f"{name} {device.node}:")
        for answer in device_info.read_info(device):
            title = protocol.INFO_COMMANDS[answer.command]
            lines.append(f"  {title}: {answer.text or answer.reason}")
    return "\n".join(lines) or tr("no device")


def _on_mouse(action) -> bool:
    """Run ``action(device)`` on the mouse; ``False`` if none is found."""
    device = mouse_settings.find_mouse()
    return device is not None and action(device)


class MouseTab(QWidget):
    """Read button, answers, and the setting controls."""

    def __init__(self, background) -> None:
        """Build the tab; ``background`` runs the device work."""
        super().__init__()
        self._background = background
        self._output = QPlainTextEdit()
        self._output.setReadOnly(True)
        self._output.setFont(QFontDatabase.systemFont(
            QFontDatabase.SystemFont.FixedFont))
        read = QPushButton(tr("mouse read"))
        read.clicked.connect(self._read)
        self._status = QLabel()
        layout = QVBoxLayout(self)
        layout.addWidget(QLabel(tr("mouse note")))
        layout.addWidget(read)
        layout.addWidget(self._output, stretch=1)
        layout.addWidget(self._settings_box())
        layout.addWidget(self._status)

    def _settings_box(self) -> QGroupBox:
        """Return polling rate, DPI and factory reset controls."""
        self._rate = QComboBox()
        for hertz in sorted(protocol.RATE_CODES.values()):
            self._rate.addItem(str(hertz), hertz)
        self._rate.setCurrentText("1000")
        self._dpi = QLineEdit("400,800,1200,1600,2400,3200")
        self._stage = QSpinBox()
        self._stage.setRange(1, protocol.MAX_DPI_STAGES)
        buttons = QHBoxLayout()
        for title, handler in ((tr("mouse apply rate"), self._apply_rate),
                               (tr("mouse apply dpi"), self._apply_dpi),
                               (tr("mouse reset"), self._reset)):
            button = QPushButton(title)
            button.clicked.connect(handler)
            buttons.addWidget(button)
        box = QGroupBox()
        form = QFormLayout(box)
        form.addRow(tr("mouse rate"), self._rate)
        form.addRow(tr("mouse dpi"), self._dpi)
        form.addRow(tr("mouse stage"), self._stage)
        form.addRow(buttons)
        return box

    def _read(self) -> None:
        """Read the information in the background and show it."""
        self._output.setPlainText(tr("working"))
        self._background.run(info_text, self._show)

    def _show(self, text) -> None:
        """Put the answers in the text box."""
        self._output.setPlainText(text or tr("no device"))

    def _confirmed(self, question: str) -> bool:
        """Ask the user before writing to the mouse."""
        answer = QMessageBox.question(self, "AJAZZ", question)
        return answer == QMessageBox.StandardButton.Yes

    def _write(self, action) -> None:
        """Run a write in the background and report the result."""
        self._status.setText(tr("working"))
        self._background.run(lambda: _on_mouse(action), self._report)

    def _report(self, ok) -> None:
        """Show whether the mouse kept the new value."""
        self._status.setText(tr("mouse done") if ok else tr("mouse failed"))

    def _apply_rate(self) -> None:
        """Write the chosen polling rate."""
        hertz = self._rate.currentData()
        if self._confirmed(f"{tr('mouse confirm')}\n{hertz} Hz"):
            self._write(lambda device: mouse_settings.set_rate(device, hertz))

    def _apply_dpi(self) -> None:
        """Write the DPI stages and the stage in use."""
        try:
            values = mouse_settings.parse_dpi_list(self._dpi.text())
        except ValueError as error:
            self._status.setText(str(error))
            return
        stage = min(self._stage.value(), len(values))
        question = f"{tr('mouse confirm')}\nDPI {values}, {stage}"
        if self._confirmed(question):
            self._write(lambda device: mouse_settings.set_dpi(
                device, values, stage - 1))

    def _reset(self) -> None:
        """Restore the factory settings after a confirmation."""
        if self._confirmed(tr("mouse reset confirm")):
            self._write(mouse_settings.factory_reset)
