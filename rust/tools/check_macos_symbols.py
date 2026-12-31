#!/usr/bin/env python3
"""Check that a macOS program only needs what an old macOS already has.

A program names the system functions it uses. If one of them is missing
on an older macOS, the program does not start there at all, even when
its file says that it supports that version. This script

* reads the list of system functions from the program (tool "nm");
* writes a small source file that mentions each of them;
* lets Apple's compiler check that file for the old macOS version. The
  compiler knows in which version each function appeared.

It must run on a Mac with Xcode. Functions Apple does not describe are
listed as "not checked". Functions the program looks up only while it
runs are not covered.

Example:

    pip install loguru
    python check_macos_symbols.py target/release/ajazz-tray --macos 10.13

Exit code 0 means everything is available, 1 means a problem was found.
"""

import argparse
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from loguru import logger

# Apple's descriptions of the parts of macOS the programs use.
HEADERS = [
    "AppKit/AppKit.h",
    "Carbon/Carbon.h",
    "CoreVideo/CoreVideo.h",
    "IOKit/IOKitLib.h",
    "IOKit/hid/IOHIDManager.h",
    "OpenGL/OpenGL.h",
    "arpa/inet.h",
    "copyfile.h",
    "crt_externs.h",
    "dirent.h",
    "dlfcn.h",
    "fcntl.h",
    "mach/mach.h",
    "mach/mach_time.h",
    "mach-o/dyld.h",
    "netdb.h",
    "objc/message.h",
    "objc/runtime.h",
    "poll.h",
    "pthread.h",
    "pwd.h",
    "signal.h",
    "spawn.h",
    "sys/event.h",
    "sys/ioctl.h",
    "sys/mman.h",
    "sys/random.h",
    "sys/socket.h",
    "sys/stat.h",
    "sys/sysctl.h",
    "sys/uio.h",
    "sys/wait.h",
    "unistd.h",
    "unwind.h",
]
# Appeared in macOS 10.14. It is always added to the list: if the compiler
# does not complain about it, the check itself is broken.
CONTROL = "NSAppearanceNameDarkAqua"
CLASS_PREFIX = "OBJC_CLASS_$_"

# One line of "nm": "(undefined) external _name (from Library)".
SYMBOL_LINE = re.compile(r"\(undefined\) external _(\S+)")
# One message of the compiler: "file:line:column: kind: text".
MESSAGE_LINE = re.compile(r":(\d+):\d+: (?:fatal )?(error|warning): (.*)$")


class CheckError(Exception):
    """The check could not be done, or a function is too new."""


def read_symbols(nm_output: str) -> list[str]:
    """Return the names a program cannot start without, sorted.

    Names marked "weak" are left out: the program starts without them.
    """
    return sorted(set(SYMBOL_LINE.findall(nm_output)))


def mention(symbol: str) -> str:
    """One line of source code that uses the given function or class."""
    if symbol.startswith(CLASS_PREFIX):
        return f"(void)[{symbol.removeprefix(CLASS_PREFIX)} class];"
    # "$" starts a mark for a variant of the same function.
    return f"(void)&{symbol.split('$')[0]};"


def make_source(symbols: list[str]) -> tuple[str, int]:
    """Return the source code and the number of the first symbol's line."""
    start = [f"#import <{header}>" for header in HEADERS]
    start.append("void check(void) {")
    lines = start + [mention(symbol) for symbol in symbols] + ["}", ""]
    return "\n".join(lines), len(start) + 1


def compile_source(source: str, macos: str) -> str:
    """Let the compiler check the source and return its messages."""
    with tempfile.TemporaryDirectory() as folder:
        file = Path(folder, "check.m")
        file.write_text(source, encoding="utf-8")
        command = ["xcrun", "clang", "-fsyntax-only", "-fno-builtin"]
        command += ["-target", f"x86_64-apple-macosx{macos}"]
        command += ["-ferror-limit=0", "-fno-caret-diagnostics"]
        command += ["-Wno-everything", "-Wunguarded-availability", str(file)]
        done = subprocess.run(
            command, capture_output=True, text=True, check=False
        )
    return done.stderr


def find_messages(
    output: str, symbols: list[str], first_line: int
) -> dict[str, dict[str, str]]:
    """Sort the messages: kind -> {symbol -> text of the message}."""
    found: dict[str, dict[str, str]] = {"error": {}, "warning": {}}
    for line in output.splitlines():
        match = MESSAGE_LINE.search(line)
        if not match:
            continue
        index = int(match[1]) - first_line
        if not 0 <= index < len(symbols):
            raise CheckError(f"the compiler failed: {line}")
        found[match[2]][symbols[index]] = match[3]
    return found


def check_symbols(symbols: list[str], macos: str) -> list[str]:
    """Check the symbols and return those Apple does not describe.

    The first run finds the names the compiler does not know. Without
    them the second run can judge all the others.
    """
    symbols = sorted({*symbols, CONTROL})
    source, first_line = make_source(symbols)
    output = compile_source(source, macos)
    unknown = find_messages(output, symbols, first_line)["error"]

    known = [symbol for symbol in symbols if symbol not in unknown]
    source, first_line = make_source(known)
    output = compile_source(source, macos)
    messages = find_messages(output, known, first_line)
    if messages["error"]:
        raise CheckError(f"the compiler failed: {messages['error']}")
    too_new = messages["warning"]
    if too_new.pop(CONTROL, None) is None:
        raise CheckError("the check does not work: it missed the test name")
    if too_new:
        raise CheckError("too new: " + "; ".join(too_new.values()))
    return sorted(unknown)


def parse_arguments() -> argparse.Namespace:
    """Read the command line options."""
    parser = argparse.ArgumentParser(
        description="Check that a macOS program only needs functions an "
        "old macOS version already has."
    )
    parser.add_argument("program", type=Path, help="the program to check")
    parser.add_argument(
        "--macos",
        default="10.13",
        help="the oldest macOS version it must start on (default: 10.13)",
    )
    return parser.parse_args()


def main() -> int:
    """Check the program named on the command line."""
    arguments = parse_arguments()
    command = ["xcrun", "nm", "-m", "-u", str(arguments.program)]
    try:
        listed = subprocess.run(
            command, capture_output=True, text=True, check=True
        )
        symbols = read_symbols(listed.stdout)
        if not symbols:
            raise CheckError("no system functions found in the program")
        unchecked = check_symbols(symbols, arguments.macos)
    except (CheckError, OSError, subprocess.CalledProcessError) as error:
        logger.error("{}: {}", arguments.program, error)
        return 1
    logger.info(
        "{}: {} system functions exist in macOS {}",
        arguments.program,
        len(symbols) - len(unchecked),
        arguments.macos,
    )
    if unchecked:
        logger.warning("not checked: {}", " ".join(unchecked))
    return 0


if __name__ == "__main__":
    sys.exit(main())
