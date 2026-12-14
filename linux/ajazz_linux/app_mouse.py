"""Mouse tab of the application window.

Reads the mouse information (identity, firmware, options, DPI table)
through the dock or the cable, the same as ``ajazz-linux info``. It
only reads: nothing is changed in the mouse.
"""

from PyQt6.QtGui import QFontDatabase
from PyQt6.QtWidgets import QLabel, QPlainTextEdit, QPushButton, QVBoxLayout
from PyQt6.QtWidgets import QWidget

from ajazz_linux import device_info, hidraw, protocol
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


class MouseTab(QWidget):
    """A "Read" button and a text box with the answers."""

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
        layout = QVBoxLayout(self)
        layout.addWidget(QLabel(tr("mouse note")))
        layout.addWidget(read)
        layout.addWidget(self._output, stretch=1)

    def _read(self) -> None:
        """Read the information in the background and show it."""
        self._output.setPlainText(tr("working"))
        self._background.run(info_text, self._show)

    def _show(self, text) -> None:
        """Put the answers in the text box."""
        self._output.setPlainText(text or tr("no device"))
