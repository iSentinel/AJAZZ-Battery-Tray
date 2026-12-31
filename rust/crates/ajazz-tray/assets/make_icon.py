#!/usr/bin/env python3
"""Draw the program icon of ajazz-tray for Windows (.ico) and macOS (.icns).

The icon is a green rounded square with a white battery that is about
three quarters full. It is used for the program file itself (Explorer,
task manager, Finder). The number shown in the tray is drawn by the program at
run time and has nothing to do with these files.

Run it again only when the look of the icon should change:

    pip install pillow loguru
    python make_icon.py            # writes ajazz-tray.ico and .icns here
    python make_icon.py --preview  # also writes ajazz-tray-preview.png
"""

import argparse
from pathlib import Path

from loguru import logger
from PIL import Image, ImageDraw

# The picture is drawn large and then scaled down, which gives smooth edges.
CANVAS = 1024
# Sizes stored inside the .ico file, in pixels. Windows picks the closest.
ICON_SIZES = [16, 24, 32, 48, 64, 128, 256]

GREEN = (0x2E, 0x9E, 0x44, 0xFF)
WHITE = (0xFF, 0xFF, 0xFF, 0xFF)
TRANSPARENT = (0, 0, 0, 0)


def draw_icon() -> Image.Image:
    """Return the icon as a large square picture with a clear background."""
    picture = Image.new("RGBA", (CANVAS, CANVAS), TRANSPARENT)
    draw = ImageDraw.Draw(picture)

    # Background: a rounded square that fills the whole canvas.
    draw.rounded_rectangle((0, 0, CANVAS - 1, CANVAS - 1), radius=200, fill=GREEN)

    # Battery body: a thick white outline.
    draw.rounded_rectangle((152, 332, 792, 692), radius=70, outline=WHITE, width=56)
    # Battery tip on the right side.
    draw.rounded_rectangle((812, 432, 872, 592), radius=24, fill=WHITE)
    # Charge inside the body, about three quarters full.
    draw.rounded_rectangle((244, 424, 604, 600), radius=24, fill=WHITE)
    return picture


def parse_arguments() -> argparse.Namespace:
    """Read the command line options."""
    parser = argparse.ArgumentParser(
        description="Draw the ajazz-tray program icon and save it as an .ico "
        "file (Windows) and an .icns file (macOS)."
    )
    parser.add_argument(
        "--output",
        type=Path,
        default=Path(__file__).with_name("ajazz-tray.ico"),
        help="where to write the Windows icon; the macOS icon goes next to it "
        "(default: ajazz-tray.ico next to this script)",
    )
    parser.add_argument(
        "--preview",
        action="store_true",
        help="also write a 256 pixel PNG next to the icon, to look at the result",
    )
    return parser.parse_args()


def main() -> None:
    """Draw the icon and write the requested files."""
    arguments = parse_arguments()
    picture = draw_icon()
    sizes = [(size, size) for size in ICON_SIZES]
    picture.save(arguments.output, format="ICO", sizes=sizes)
    logger.info("Icon written to {}", arguments.output)
    mac_path = arguments.output.with_suffix(".icns")
    # The usual sizes for macOS are chosen by the picture library.
    picture.save(mac_path, format="ICNS")
    logger.info("Icon written to {}", mac_path)
    if arguments.preview:
        preview_path = arguments.output.with_name("ajazz-tray-preview.png")
        picture.resize((256, 256), Image.LANCZOS).save(preview_path)
        logger.info("Preview written to {}", preview_path)


if __name__ == "__main__":
    main()
