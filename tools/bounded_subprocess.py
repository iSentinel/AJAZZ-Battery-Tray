"""Bound direct-child subprocess output without retaining unneeded diagnostics."""

from pathlib import Path
from queue import Empty, Queue
import subprocess
from threading import Thread
import time
from typing import BinaryIO


def read_pipe(stream: BinaryIO, limit: int, results: Queue, name: str) -> None:
    """Retain at most limit plus one byte and report EOF, overflow or I/O error."""
    data = bytearray()
    try:
        while len(data) <= limit:
            chunk = stream.read(limit + 1 - len(data))
            if not chunk:
                break
            data.extend(chunk)
        results.put((name, bytes(data)))
    except (OSError, ValueError) as error:
        results.put((name, error))


def collect_pipes(process: subprocess.Popen, command: list[str], deadline: float,
                  timeout: float, limit: int) -> bytes:
    """Read available pipes concurrently with one shared deadline."""
    results = Queue(maxsize=2)
    streams = [(process.stdout, limit, 'stdout')]
    if process.stderr is not None:
        streams.append((process.stderr, 0, 'stderr'))
    for stream, budget, name in streams:
        Thread(target=read_pipe, args=(stream, budget, results, name), daemon=True).start()
    stdout = b''
    for _ in streams:
        try:
            name, data = results.get(timeout=max(0, deadline - time.monotonic()))
        except Empty as error:
            raise subprocess.TimeoutExpired(command, timeout) from error
        if isinstance(data, Exception):
            raise data
        if (name == 'stderr' and data) or len(data) > limit:
            raise ValueError('Unexpected subprocess output')
        if name == 'stdout':
            stdout = data
    return stdout


def capture(command: list[str], timeout: float, limit: int, *,
            cwd: Path | None = None, merge_stderr: bool = False,
            discard_stderr: bool = False) -> bytes:
    """Bound direct-child pipe memory and reap it on every outcome."""
    if type(limit) is not int or limit <= 0 or not 0 < timeout < float("inf"):
        raise ValueError("Invalid subprocess budget")
    if merge_stderr and discard_stderr:
        raise ValueError("Conflicting stderr policies")
    stderr = subprocess.STDOUT if merge_stderr else subprocess.PIPE
    if discard_stderr:
        stderr = subprocess.DEVNULL
    deadline = time.monotonic() + timeout
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=stderr,
                          cwd=cwd, bufsize=0) as process:
        try:
            stdout = collect_pipes(process, command, deadline, timeout, limit)
            code = process.wait(timeout=max(0, deadline - time.monotonic()))
            if code:
                raise subprocess.CalledProcessError(code, command, output=stdout)
            return stdout
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()
