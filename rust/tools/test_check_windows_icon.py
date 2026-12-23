"""Tests for check_windows_icon.py.

They build tiny program files in memory with chosen resources, so no
Windows and no real build is needed:

    python -m unittest test_check_windows_icon.py
"""

import struct
import unittest

from check_windows_icon import (
    RT_GROUP_ICON,
    RT_ICON,
    RT_VERSION,
    CheckError,
    check_file,
)

DESCRIPTION = "AJAZZ Battery Tray (Rust experiment)"
# Where the only section of the test file sits in memory and in the file.
SECTION_ADDRESS = 0x1000
SECTION_START = 0x200


def version_info(description: str) -> bytes:
    """A piece of version information that holds the description."""
    key = "FileDescription\0".encode("utf-16-le")
    padding = b"\0" * (-len(key) % 4)
    return b"\0" * 8 + key + padding + (description + "\0").encode("utf-16-le")


def icon_group(pictures: dict[int, bytes]) -> bytes:
    """An icon group that names the given pictures."""
    group = struct.pack("<HHH", 0, 1, len(pictures))
    for number, content in pictures.items():
        group += struct.pack(
            "<BBBBHHIH", 32, 32, 0, 0, 1, 32, len(content), number
        )
    return group


def resource_section(resources: dict[int, dict[int, bytes]]) -> bytes:
    """Lay out a resource table: type -> number -> one language -> content."""
    items = [
        (kind, number, content)
        for kind, names in resources.items()
        for number, content in names.items()
    ]
    root_size = 16 + 8 * len(resources)
    names_size = sum(16 + 8 * len(names) for names in resources.values())
    languages_at = root_size + names_size
    entries_at = languages_at + 24 * len(items)
    content_at = entries_at + 16 * len(items)
    root = struct.pack("<12xHH", 0, len(resources))
    names_part, languages, entries, contents = b"", b"", b"", b""
    index = 0
    for kind, names in resources.items():
        root += struct.pack(
            "<II", kind, (root_size + len(names_part)) | 0x80000000
        )
        names_part += struct.pack("<12xHH", 0, len(names))
        for number, content in names.items():
            names_part += struct.pack(
                "<II", number, (languages_at + 24 * index) | 0x80000000
            )
            languages += struct.pack(
                "<12xHHII", 0, 1, 0x409, entries_at + 16 * index
            )
            address = SECTION_ADDRESS + content_at + len(contents)
            entries += struct.pack("<IIII", address, len(content), 0, 0)
            contents += content
            index += 1
    return root + names_part + languages + entries + contents


def program_file(resources: dict[int, dict[int, bytes]]) -> bytes:
    """A minimal 64-bit program file whose only section holds resources."""
    section = resource_section(resources)
    optional = bytearray(240)
    struct.pack_into("<H", optional, 0, 0x20B)
    struct.pack_into(
        "<II", optional, 112 + 8 * 2, SECTION_ADDRESS, len(section)
    )
    header = b"PE\0\0" + struct.pack("<HH12xHH", 0x8664, 1, len(optional), 0)
    table = struct.pack(
        "<8sIIII16x",
        b".rsrc",
        len(section),
        SECTION_ADDRESS,
        len(section),
        SECTION_START,
    )
    start = b"MZ" + b"\0" * 58 + struct.pack("<I", 0x40)
    body = start + header + bytes(optional) + table
    return body.ljust(SECTION_START, b"\0") + section


def complete_resources() -> dict[int, dict[int, bytes]]:
    """Resources of a good file: two pictures, their group, a description."""
    pictures = {1: b"small picture", 2: b"a larger picture"}
    return {
        RT_ICON: dict(pictures),
        RT_GROUP_ICON: {1: icon_group(pictures)},
        RT_VERSION: {1: version_info(DESCRIPTION)},
    }


class CheckWindowsIconTest(unittest.TestCase):
    """What the check accepts and what it must refuse."""

    def assert_refused(self, resources, reason):
        """The file with these resources fails with this reason."""
        with self.assertRaisesRegex(CheckError, reason):
            check_file(program_file(resources), DESCRIPTION)

    def test_complete_file_passes(self):
        data = program_file(complete_resources())
        self.assertEqual(check_file(data, DESCRIPTION), 2)

    def test_version_information_without_an_icon_fails(self):
        resources = complete_resources()
        del resources[RT_GROUP_ICON]
        del resources[RT_ICON]
        self.assert_refused(resources, "no icon group")

    def test_group_that_names_a_missing_picture_fails(self):
        resources = complete_resources()
        del resources[RT_ICON][2]
        self.assert_refused(resources, "named but not stored")

    def test_picture_of_the_wrong_size_fails(self):
        resources = complete_resources()
        resources[RT_ICON][1] = b"cut"
        self.assert_refused(resources, "wrong size")

    def test_wrong_or_missing_description_fails(self):
        resources = complete_resources()
        resources[RT_VERSION] = {1: version_info("Something else")}
        self.assert_refused(resources, "description is 'Something else'")
        del resources[RT_VERSION]
        self.assert_refused(resources, "no description")

    def test_file_without_resources_or_not_a_program_fails(self):
        self.assert_refused({}, "no icon group")
        with self.assertRaisesRegex(CheckError, "not a Windows program file"):
            check_file(b"plain text, not a program", DESCRIPTION)


if __name__ == "__main__":
    unittest.main()
