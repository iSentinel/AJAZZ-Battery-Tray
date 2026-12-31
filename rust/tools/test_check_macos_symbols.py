"""Tests for check_macos_symbols.py that need no Mac.

    python -m unittest test_check_macos_symbols.py
"""

import unittest
from unittest import mock

import check_macos_symbols
from check_macos_symbols import (
    CONTROL,
    CheckError,
    check_symbols,
    make_source,
    mention,
    read_symbols,
)

NM_OUTPUT = """\
                 (undefined) external _close (from libSystem)
                 (undefined) weak external _newer (from libSystem)
                 (undefined) external _OBJC_CLASS_$_NSMenu (from AppKit)
                 (undefined) external _close (from libSystem)
"""


def fake_compiler(too_new: set[str], unknown: set[str]):
    """A stand-in for the compiler that knows the given names."""

    def compile_source(source: str, _macos: str) -> str:
        lines = []
        for number, line in enumerate(source.splitlines(), start=1):
            name = line.removeprefix("(void)&").removesuffix(";")
            if name in unknown:
                lines.append(f"check.m:{number}:8: error: undeclared {name}")
            if name in too_new:
                lines.append(f"check.m:{number}:8: warning: {name} is new")
        return "\n".join(lines)

    return mock.patch.object(
        check_macos_symbols, "compile_source", compile_source
    )


class SymbolTests(unittest.TestCase):
    """Reading the names and judging the answers of the compiler."""

    def test_reads_required_names_once_and_skips_weak_ones(self) -> None:
        self.assertEqual(
            read_symbols(NM_OUTPUT), ["OBJC_CLASS_$_NSMenu", "close"]
        )

    def test_mentions_classes_and_variants(self) -> None:
        self.assertEqual(mention("OBJC_CLASS_$_NSMenu"), "(void)[NSMenu class];")
        self.assertEqual(mention("stat$INODE64"), "(void)&stat;")

    def test_first_line_points_at_the_first_symbol(self) -> None:
        source, first_line = make_source(["close"])
        self.assertEqual(source.splitlines()[first_line - 1], "(void)&close;")

    def test_accepts_old_names_and_lists_unknown_ones(self) -> None:
        with fake_compiler({CONTROL}, {"secret"}):
            self.assertEqual(check_symbols(["close", "secret"], "10.13"), ["secret"])

    def test_refuses_a_name_that_is_too_new(self) -> None:
        with fake_compiler({CONTROL, "fresh"}, set()):
            with self.assertRaisesRegex(CheckError, "fresh is new"):
                check_symbols(["close", "fresh"], "10.13")

    def test_refuses_when_the_check_itself_does_not_work(self) -> None:
        with fake_compiler(set(), set()):
            with self.assertRaisesRegex(CheckError, "does not work"):
                check_symbols(["close"], "10.13")


if __name__ == "__main__":
    unittest.main()
