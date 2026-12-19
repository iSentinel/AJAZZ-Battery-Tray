"""Turn a picture file (PNG, JPEG, ...) into dock screen pixels.

Needs PyQt6 (the same package as the tray icon). The picture is shrunk
to fit the 128 x 128 screen, keeping its proportions.
"""

from PyQt6.QtCore import Qt
from PyQt6.QtGui import QImage

from ajazz_linux import protocol


def load_picture(path: str,
                 edge: int = protocol.MAX_PICTURE_EDGE
                 ) -> tuple[int, int, bytes]:
    """Read ``path`` and return ``(width, height, pixels)``.

    Pixels are RGB565 with the high byte first, row by row, the same as
    :func:`ajazz_linux.screen.render_text` returns.

    Raises:
        ValueError: When the file cannot be read as a picture.
    """
    picture = QImage(path)
    if picture.isNull():
        raise ValueError(f"not a picture: {path}")
    if picture.width() > edge or picture.height() > edge:
        picture = picture.scaled(
            edge, edge, Qt.AspectRatioMode.KeepAspectRatio,
            Qt.TransformationMode.SmoothTransformation)
    picture = picture.convertToFormat(QImage.Format.Format_RGB16)
    return picture.width(), picture.height(), _big_endian_rows(picture)


def _big_endian_rows(picture: QImage) -> bytes:
    """Copy the RGB565 rows and put the high byte of each pixel first.

    Qt keeps each row padded to a multiple of 4 bytes and stores the
    low byte first, so both are fixed here.
    """
    bits = picture.constBits()
    bits.setsize(picture.sizeInBytes())
    data = bytes(bits)
    row_bytes = picture.width() * 2
    rows = bytearray()
    for row in range(picture.height()):
        start = row * picture.bytesPerLine()
        line = data[start:start + row_bytes]
        swapped = bytearray(row_bytes)
        swapped[0::2], swapped[1::2] = line[1::2], line[0::2]
        rows += swapped
    return bytes(rows)
