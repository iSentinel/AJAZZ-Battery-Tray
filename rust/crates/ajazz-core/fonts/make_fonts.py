"""Make the glyph files that the dock screen panel is drawn with.

The programs do not need this script: its results (``big.bin``,
``medium.bin`` and ``small.bin``) are stored next to it. Run it again
only to add a character or change a size:

    pip install loguru pillow
    python make_fonts.py Inter-Bold.otf

Layout of a glyph file: one byte with the height, then for every glyph
its character (4 bytes, little endian), its width (1 byte) and one
brightness byte (0 to 255) per pixel, column by column from top to
bottom.
"""

import argparse
from pathlib import Path

from loguru import logger
from PIL import Image, ImageDraw, ImageFont

DIGITS = "0123456789"
# File name: (size in pixels, characters). The letters are those of the
# day names, mouse models and labels in English, Russian and Ukrainian.
FONTS = {
    "big.bin": (42, DIGITS + "%"),
    "medium.bin": (15, DIGITS + ".% MOTUWEHFRSAJPXouse"
                               "ПНВТСРЧБДМышьиша"),
    "small.bin": (10, DIGITS + "% CPURAM"),
}


def vertical_range(font: ImageFont.FreeTypeFont,
                   characters: str) -> tuple[int, int]:
    """Return the first and last pixel row used by any character."""
    boxes = [font.getbbox(char) for char in characters if char != " "]
    return min(box[1] for box in boxes), max(box[3] for box in boxes)


def glyph_bytes(font: ImageFont.FreeTypeFont, char: str, width: int,
                rows: tuple[int, int]) -> bytes:
    """Return one glyph: character, width, then its pixels by column."""
    top, bottom = rows
    image = Image.new("L", (width, bottom - top))
    ImageDraw.Draw(image).text((width / 2, -top), char, font=font,
                               fill=255, anchor="ma")
    pixels = image.transpose(Image.Transpose.TRANSPOSE).tobytes()
    return ord(char).to_bytes(4, "little") + bytes([width]) + pixels


def font_bytes(path: Path, size: int, characters: str) -> bytes:
    """Return a whole glyph file.

    All digits get the same width, so that the text around a number
    does not move when the number changes.
    """
    font = ImageFont.truetype(str(path), size)
    characters = "".join(sorted(set(characters)))
    rows = vertical_range(font, characters)
    digit_width = max(round(font.getlength(digit)) for digit in DIGITS)
    glyphs = [glyph_bytes(font, char,
                          digit_width if char in DIGITS
                          else round(font.getlength(char)), rows)
              for char in characters]
    return bytes([rows[1] - rows[0]]) + b"".join(glyphs)


def main() -> None:
    """Write every glyph file next to this script."""
    parser = argparse.ArgumentParser(
        description="Make the glyph files of the dock screen panel.")
    parser.add_argument("font", type=Path, help="path of Inter-Bold.otf")
    source = parser.parse_args().font
    for name, (size, characters) in FONTS.items():
        data = font_bytes(source, size, characters)
        Path(__file__).with_name(name).write_bytes(data)
        logger.info("{}: height {}, {} bytes", name, data[0], len(data))


if __name__ == "__main__":
    main()
