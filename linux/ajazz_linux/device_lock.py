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


class DeviceBusy(OSError):
    """Another program (or thread) is using the device right now.

    It is an ``OSError``, so code that already handles "transfer
    failed" also handles "device busy" and sends nothing.
    """


def _thread_lock(key: str) -> threading.RLock:
    """Return the in-process lock for one device file."""
    with _registry_guard:
        return _thread_locks.setdefault(key, threading.RLock())


def _lock_device(node: Path, deadline: float) -> int:
    """Open ``node`` and lock it; return the open file descriptor.

    Raises:
        DeviceBusy: If another process keeps the lock past ``deadline``.
        OSError: If the device file cannot be opened (unplugged, no
            permission).
    """
    fd = os.open(node, os.O_RDWR | os.O_CLOEXEC)
    while True:
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return fd
        except BlockingIOError:
            if time.monotonic() >= deadline:
                os.close(fd)
                raise DeviceBusy(f"{node} is used by another program")
            time.sleep(RETRY_PAUSE)


@contextmanager
def transaction(node: Path,
                wait: float | None = None) -> Iterator[None]:
    """Keep other threads and processes away from ``node`` meanwhile.

    Args:
        node: Device file, for example ``/dev/hidraw3``.
        wait: Seconds to wait if the device is busy
            (:data:`DEFAULT_WAIT` when not given).

    Raises:
        DeviceBusy: If the device is still busy after ``wait`` seconds.
        OSError: If the device file cannot be opened.
    """
    wait = DEFAULT_WAIT if wait is None else wait
    key = os.path.realpath(node)  # same device, however it is spelled
    deadline = time.monotonic() + wait
    local = _thread_lock(key)
    if not local.acquire(timeout=max(wait, 0)):
        raise DeviceBusy(f"{node} is used by another task of this program")
    try:
        entry = _held.get(key)
        if entry is None:  # first (outer) transaction in this thread
            entry = _held[key] = [_lock_device(Path(key), deadline), 0]
            logger.trace("{}: device lock taken", key)
        entry[1] += 1
        try:
            yield
        finally:
            entry[1] -= 1
            if entry[1] == 0:  # outer transaction ends: free the device
                del _held[key]
                os.close(entry[0])  # closing the file releases the lock
                logger.trace("{}: device lock released", key)
    finally:
        local.release()
