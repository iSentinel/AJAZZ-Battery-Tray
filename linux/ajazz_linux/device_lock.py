"""One program at a time per device: a lock shared by all processes.

The tray, the daemon, the window and the command line can all run at
the same time. Each one talks to the dock through its own open
``/dev/hidrawN`` file, and the dock cannot tell them apart. If two of
them mix their messages (for example the daemon asks for the battery
while the window is in the middle of a DPI change), the answers get
mixed up as well.

:func:`transaction` prevents that. It locks the device file itself
(``/dev/hidraw3``) with ``flock``. Every program that opens that file
sees the same lock, whoever started it and from where: a desktop
session, an SSH login, another user allowed to use the device, a
systemd service or a Flatpak copy. No extra lock folder is needed, so
there is nothing in ``/tmp`` that another user could replace. The
operating system frees the lock by itself when the program ends, even
after a crash. Opening the file to lock it sends nothing to the device.

Rules:

* Wrap one complete exchange in ``with transaction(device.node):`` -
  a battery read, a whole picture upload, or "read settings, write,
  read back". :class:`ajazz_linux.hidraw.FeatureChannel` takes the
  lock too, so even a single message is never mixed with another.
* The transaction gives back the open, locked file. Messages must go
  through that same file (``FeatureChannel`` does this), never through
  a second ``open()`` of the path: if the device was unplugged and a
  different one got the same ``/dev/hidrawN`` name, a new ``open()``
  would reach the new device, which is not the one that was locked.
* Each time the lock is taken (also in a nested ``with``), the path is
  checked to still lead to the locked file. If it does not (device
  replaced), :class:`DeviceReplaced` is raised and nothing is sent.
* The lock can be taken again by the same thread (nested calls are
  fine). Other threads and other processes wait.
* If the device stays busy longer than ``wait`` seconds,
  :class:`DeviceBusy` is raised and nothing is sent.
"""

from __future__ import annotations

import fcntl
import os
import threading
import time
from contextlib import contextmanager
from pathlib import Path
from typing import Iterator

from loguru import logger

# Longest wait for another program to finish with the device. A full
# DPI change through the dock (read, write, read back) takes up to
# about 7 seconds, so a normal battery check waits it out.
DEFAULT_WAIT = 10.0

# Pause between two tries while another process holds the lock.
RETRY_PAUSE = 0.05

# Device file -> lock shared by the threads of this process.
_thread_locks: dict[str, threading.RLock] = {}
# Device file -> [open locked file, how many nested transactions].
# Only the thread that holds the matching thread lock touches an entry.
_held: dict[str, list[int]] = {}
# Protects the creation of new entries in ``_thread_locks``.
_registry_guard = threading.Lock()


class DeviceReplaced(OSError):
    """The device file now belongs to another device than the locked one.

    Happens when the device is unplugged and something else is plugged
    in under the same name during a transaction.
    """


class DeviceBusy(OSError):
    """Another program (or thread) is using the device right now.

    It is an ``OSError``, so code that already handles "transfer
    failed" also handles "device busy" and sends nothing.
    """


def _thread_lock(key: str) -> threading.RLock:
    """Return the in-process lock for one device file."""
    with _registry_guard:
        return _thread_locks.setdefault(key, threading.RLock())


def check_same_device(fd: int, node: Path) -> None:
    """Make sure the path ``node`` still leads to the open file ``fd``.

    Raises:
        DeviceReplaced: If the path now leads to another file, or to
            nothing (the device was unplugged).
    """
    try:
        now = os.stat(node)
    except FileNotFoundError:
        raise DeviceReplaced(f"{node} was unplugged") from None
    opened = os.fstat(fd)
    if (now.st_dev, now.st_ino, now.st_rdev) != (
            opened.st_dev, opened.st_ino, opened.st_rdev):
        raise DeviceReplaced(f"{node} now belongs to another device")


def _wait_for_flock(fd: int, node: Path, deadline: float) -> None:
    """Lock the open file ``fd``, trying again until ``deadline``.

    Raises:
        DeviceBusy: If another process keeps the lock past ``deadline``.
        OSError: If locking fails for another reason.
    """
    while True:
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return
        except BlockingIOError:
            if time.monotonic() >= deadline:
                raise DeviceBusy(f"{node} is used by another program")
            time.sleep(RETRY_PAUSE)


def _lock_device(node: Path, deadline: float) -> int:
    """Open ``node`` and lock it; return the open file descriptor.

    Raises:
        DeviceBusy: If another process keeps the lock past ``deadline``.
        DeviceReplaced: If the device changed while waiting.
        OSError: If the device file cannot be opened or locked.
    """
    fd = os.open(node, os.O_RDWR | os.O_CLOEXEC)
    try:
        _wait_for_flock(fd, node, deadline)
        # The wait can be long: check nobody swapped the device meanwhile.
        check_same_device(fd, node)
    except BaseException:  # any failure: do not leave the file open
        os.close(fd)
        raise
    return fd


@contextmanager
def transaction(node: Path,
                wait: float | None = None) -> Iterator[int]:
    """Keep other threads and processes away from ``node`` meanwhile.

    Args:
        node: Device file, for example ``/dev/hidraw3``.
        wait: Seconds to wait if the device is busy
            (:data:`DEFAULT_WAIT` when not given).

    Yields:
        The open, locked device file (a file descriptor). Use it for
        every message of the transaction; it is closed at the end.

    Raises:
        DeviceBusy: If the device is still busy after ``wait`` seconds.
        DeviceReplaced: If the path no longer leads to the locked file.
        OSError: If the device file cannot be opened.
    """
    wait = DEFAULT_WAIT if wait is None else wait
    key = os.path.realpath(node)  # same device, however it is spelled
    deadline = time.monotonic() + wait
    local = _thread_lock(key)
    if not local.acquire(timeout=max(wait, 0)):
        raise DeviceBusy(f"{node} is used by another task of this program")
    try:
        entry = _enter(key, deadline)
        try:
            yield entry[0]
        finally:
            _leave(key, entry)
    finally:
        local.release()


def _enter(key: str, deadline: float) -> list[int]:
    """Count one more transaction on ``key``; lock it if it is the first.

    Called with the thread lock of ``key`` held.
    """
    entry = _held.get(key)
    if entry is None:  # first (outer) transaction in this thread
        entry = _held[key] = [_lock_device(Path(key), deadline), 0]
        logger.trace("{}: device lock taken", key)
    else:  # nested: the path must still lead to the locked file
        check_same_device(entry[0], Path(key))
    entry[1] += 1
    return entry


def _leave(key: str, entry: list[int]) -> None:
    """Count one transaction less; free the device after the outer one."""
    entry[1] -= 1
    if entry[1] == 0:
        del _held[key]
        os.close(entry[0])  # closing the file releases the lock
        logger.trace("{}: device lock released", key)
