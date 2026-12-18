"""One program at a time per device: a lock shared by all processes.

The tray, the daemon, the window and the command line can all run at
the same time. Each one talks to the dock through its own open
``/dev/hidrawN`` file, and the dock cannot tell them apart. If two of
them mix their messages (for example the daemon asks for the battery
while the window is in the middle of a DPI change), the answers get
mixed up as well.

:func:`transaction` prevents that. It takes a lock file named after
the device (``hidraw3.lock``) in the user's runtime folder
(``$XDG_RUNTIME_DIR/ajazz-linux``, usually ``/run/user/1000``). The
operating system lets only one process hold that lock, and frees it
by itself when the process ends, even after a crash.

Rules:

* Wrap one complete exchange in ``with transaction(device.node):`` -
  a battery read, a whole picture upload, or "read settings, write,
  read back". :class:`ajazz_linux.hidraw.FeatureChannel` takes the
  lock too, so even a single message is never mixed with another.
* The lock can be taken again by the same thread (nested calls are
  fine). Other threads and other processes wait.
* If the device stays busy longer than ``wait`` seconds,
  :class:`DeviceBusy` is raised and nothing is sent.

Note: a Flatpak copy has its own runtime folder, so it does not share
the lock with a copy installed on the system. Use one of them at a time.
"""

from __future__ import annotations

import fcntl
import os
import tempfile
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

# Device file name -> lock shared by the threads of this process.
_thread_locks: dict[str, threading.RLock] = {}
# Device file name -> [open lock file, how many nested transactions].
# Only the thread that holds the matching thread lock touches an entry.
_held: dict[str, list[int]] = {}
# Protects the creation of new entries in ``_thread_locks``.
_registry_guard = threading.Lock()


class DeviceBusy(OSError):
    """Another program (or thread) is using the device right now.

    It is an ``OSError``, so code that already handles "transfer
    failed" also handles "device busy" and sends nothing.
    """


def lock_dir() -> Path:
    """Return the folder for lock files (created when needed)."""
    runtime = os.environ.get("XDG_RUNTIME_DIR")
    if runtime:
        return Path(runtime) / "ajazz-linux"
    # No runtime folder (rare, e.g. a plain ssh session): use a
    # private folder in /tmp that includes the user ID.
    return Path(tempfile.gettempdir()) / f"ajazz-linux-{os.getuid()}"


def _thread_lock(key: str) -> threading.RLock:
    """Return the in-process lock for one device file."""
    with _registry_guard:
        return _thread_locks.setdefault(key, threading.RLock())


def _lock_file(key: str, deadline: float) -> int:
    """Open and lock ``<key>.lock``; return its file descriptor.

    Raises:
        DeviceBusy: If another process keeps the lock past ``deadline``.
    """
    folder = lock_dir()
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    fd = os.open(folder / f"{key}.lock", os.O_RDWR | os.O_CREAT, 0o600)
    while True:
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return fd
        except BlockingIOError:
            if time.monotonic() >= deadline:
                os.close(fd)
                raise DeviceBusy(f"{key} is used by another program")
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
    """
    wait = DEFAULT_WAIT if wait is None else wait
    key = Path(node).name
    deadline = time.monotonic() + wait
    local = _thread_lock(key)
    if not local.acquire(timeout=max(wait, 0)):
        raise DeviceBusy(f"{key} is used by another task of this program")
    try:
        entry = _held.get(key)
        if entry is None:  # first (outer) transaction in this thread
            entry = _held[key] = [_lock_file(key, deadline), 0]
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
