#!/usr/bin/env python3
"""Check that a Windows program file really carries its icon and description.

The build adds an icon and a description to ajazz-tray.exe. This script
opens the built file, reads the list of resources stored inside it and
fails unless all of this is true:

* there is at least one icon group (what Explorer shows);
* every picture the icon group names is stored in the file and has the
  size the group says;
* the stored "FileDescription" text equals the expected one.

A file that has version information but no icon fails the check.

Example:

    pip install loguru
    python check_windows_icon.py target/release/ajazz-tray.exe \
        --description "AJAZZ Battery Tray (Rust experiment)"

Exit code 0 means the file is fine, 1 means a problem was found.
"""

import argparse
import struct
import sys
from pathlib import Path

from loguru import logger

# Resource type numbers defined by Windows.
RT_ICON = 3
RT_GROUP_ICON = 14
RT_VERSION = 16

# Position of the resource table in the list of data tables of the file.
RESOURCE_TABLE_INDEX = 2
# A set top bit marks "this entry points to another directory".
SUBDIRECTORY_FLAG = 0x80000000
DESCRIPTION_KEY = "FileDescription"


class CheckError(Exception):
    """The file is not a valid program file or lacks what is expected."""


def read_sections(data: bytes) -> tuple[list[tuple[int, int, int]], int]:
    """Return the sections of a program file and where its resources start.

    Each section is (address in memory, size, position in the file). The
    second value is the memory address of the resource table, 0 if none.
    """
    if data[:2] != b"MZ" or len(data) < 0x40:
        raise CheckError("not a Windows program file")
    header = struct.unpack_from("<I", data, 0x3C)[0]
    if not data.startswith(b"PE\0\0", header):
        raise CheckError("not a Windows program file")
    section_count, optional_size = struct.unpack_from(
        "<H12xH", data, header + 6
    )
    optional = header + 24
    is_64_bit = struct.unpack_from("<H", data, optional)[0] == 0x20B
    tables = optional + (112 if is_64_bit else 96)
    resources = struct.unpack_from(
        "<I", data, tables + 8 * RESOURCE_TABLE_INDEX
    )[0]
    sections = []
    for index in range(section_count):
        start = optional + optional_size + 40 * index
        size, address, raw_size, raw_start = struct.unpack_from(
            "<IIII", data, start + 8
        )
        sections.append((address, max(size, raw_size), raw_start))
    return sections, resources


def file_position(sections: list[tuple[int, int, int]], address: int) -> int:
    """Turn a memory address into a position in the file."""
    for start, size, raw_start in sections:
        if start <= address < start + size:
            return raw_start + address - start
    raise CheckError(f"address {address:#x} is outside every section")


def read_directory(data: bytes, base: int, offset: int) -> dict[int, int]:
    """Read one resource directory: entry number -> where it points.

    Entries with a text name instead of a number are skipped; the icon
    and the version information always use numbers.
    """
    named, numbered = struct.unpack_from("<HH", data, base + offset + 12)
    entries = {}
    for index in range(named, named + numbered):
        number, target = struct.unpack_from(
            "<II", data, base + offset + 16 + 8 * index
        )
        entries[number] = target
    return entries


def read_resources(data: bytes) -> dict[int, dict[int, bytes]]:
    """Return every numbered resource: type -> {number -> content}."""
    sections, resources_address = read_sections(data)
    if resources_address == 0:
        return {}
    base = file_position(sections, resources_address)
    found: dict[int, dict[int, bytes]] = {}
    for kind, names_at in read_directory(data, base, 0).items():
        names = read_directory(data, base, names_at & ~SUBDIRECTORY_FLAG)
        for number, languages_at in names.items():
            languages = read_directory(
                data, base, languages_at & ~SUBDIRECTORY_FLAG
            )
            if not languages:
                continue
            # One language is enough: take the first one stored.
            entry = base + next(iter(languages.values()))
            address, size = struct.unpack_from("<II", data, entry)
            start = file_position(sections, address)
            end = start + size
            found.setdefault(kind, {})[number] = data[start:end]
    return found


def check_icons(resources: dict[int, dict[int, bytes]]) -> int:
    """Check the icon groups and return how many pictures they name."""
    groups = resources.get(RT_GROUP_ICON, {})
    pictures = resources.get(RT_ICON, {})
    if not groups:
        raise CheckError("the file has no icon group")
    total = 0
    for group in groups.values():
        reserved, kind, count = struct.unpack_from("<HHH", group, 0)
        if (reserved, kind) != (0, 1) or count == 0:
            raise CheckError("an icon group is empty or damaged")
        for index in range(count):
            size, number = struct.unpack_from("<IH", group, 6 + 14 * index + 8)
            if number not in pictures:
                raise CheckError(
                    f"icon picture {number} is named but not stored"
                )
            if len(pictures[number]) != size or size == 0:
                raise CheckError(f"icon picture {number} has the wrong size")
        total += count
    return total


def read_description(resources: dict[int, dict[int, bytes]]) -> str:
    """Return the stored "FileDescription" text."""
    for version in resources.get(RT_VERSION, {}).values():
        key = (DESCRIPTION_KEY + "\0").encode("utf-16-le")
        start = version.find(key)
        if start < 0:
            continue
        # The value follows the key, aligned to a multiple of four bytes.
        value_start = (start + len(key) + 3) & ~3
        end = value_start
        while end + 1 < len(version) and version[end] | version[end + 1]:
            end += 2
        return version[value_start:end].decode("utf-16-le")
    raise CheckError("the file has no description")


def check_file(data: bytes, expected_description: str) -> int:
    """Run every check and return the number of icon pictures."""
    resources = read_resources(data)
    pictures = check_icons(resources)
    description = read_description(resources)
    if description != expected_description:
        raise CheckError(
            f"description is {description!r}, "
            f"expected {expected_description!r}"
        )
    return pictures


def parse_arguments() -> argparse.Namespace:
    """Read the command line options."""
    parser = argparse.ArgumentParser(
        description="Check that a Windows program file carries its icon "
        "and the expected description."
    )
    parser.add_argument("program", type=Path, help="the .exe file to check")
    parser.add_argument(
        "--description",
        required=True,
        help='the expected "FileDescription" text of the file',
    )
    return parser.parse_args()


def main() -> int:
    """Check the file named on the command line."""
    arguments = parse_arguments()
    try:
        pictures = check_file(
            arguments.program.read_bytes(), arguments.description
        )
    except (CheckError, OSError, struct.error) as error:
        logger.error("{}: {}", arguments.program, error)
        return 1
    logger.info(
        "{}: icon with {} pictures and the description are in place",
        arguments.program,
        pictures,
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
