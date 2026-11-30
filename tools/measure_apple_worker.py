#!/usr/bin/env python3
"""Measure synthetic Apple worker startup, not USB or CPU performance."""
import argparse
import csv
import math
from queue import Empty, Queue
import subprocess
import sys
from threading import Thread
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import BinaryIO

from run_offline_qa import parse_evidence_json

MAX_RESPONSE = 4096
EXPECTED = {"kind": "synthetic", "percent": None, "presence": "unknown"}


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
                  timeout: float) -> bytes:
    """Read stdout and stderr concurrently with one shared deadline."""
    results = Queue(maxsize=2)
    for stream, limit, name in ((process.stdout, MAX_RESPONSE, 'stdout'),
                                (process.stderr, 0, 'stderr')):
        Thread(target=read_pipe, args=(stream, limit, results, name), daemon=True).start()
    stdout = b''
    for _ in range(2):
        try:
            name, data = results.get(timeout=max(0, deadline - time.monotonic()))
        except Empty as error:
            raise subprocess.TimeoutExpired(command, timeout) from error
        if isinstance(data, Exception):
            raise data
        if (name == 'stderr' and data) or len(data) > MAX_RESPONSE:
            raise ValueError('Unexpected synthetic worker output')
        if name == 'stdout':
            stdout = data
    return stdout


def capture_sample(command: list[str], timeout: float) -> bytes:
    """Bound direct-worker pipe memory and reap the child on every outcome."""
    deadline = time.monotonic() + timeout
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, bufsize=0) as process:
        try:
            stdout = collect_pipes(process, command, deadline, timeout)
            code = process.wait(timeout=max(0, deadline - time.monotonic()))
            if code:
                raise subprocess.CalledProcessError(code, command)
            return stdout
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()


def measure(executable: Path, timeout: float) -> tuple[float, int]:
    """Run one fixed synthetic sample with a bounded deadline."""
    started = time.monotonic()
    raw = capture_sample([str(executable), "--internal-poll-sample"], timeout)
    elapsed = (time.monotonic() - started) * 1000
    if (len(raw) > MAX_RESPONSE
            or parse_evidence_json(raw, allow_bom=True) != EXPECTED):
        raise ValueError("Unexpected synthetic worker response")
    return elapsed, len(raw)


def quantile(values: list[float], fraction: float) -> float:
    """Return the nearest-rank quantile."""
    return sorted(values)[math.ceil(len(values) * fraction) - 1]


def collect(executable: Path, output: Path, iterations: int,
            timeout: float) -> list[float]:
    """Store measurements incrementally and never overwrite existing CSV."""
    values = []
    with output.open("x", encoding="utf-8", newline="") as handle:
        writer = csv.writer(handle)
        writer.writerow(["iteration", "utc", "elapsed_ms", "stdout_bytes"])
        handle.flush()
        for index in range(1, iterations + 1):
            elapsed, count = measure(executable, timeout)
            writer.writerow([
                index, datetime.now(timezone.utc).isoformat(),
                f"{elapsed:.3f}", count,
            ])
            handle.flush()
            values.append(elapsed)
    return values


def main(argv: list[str] | None = None) -> int:
    """Validate options, support a side-effect-free dry run."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--iterations", type=int, default=20)
    parser.add_argument("--timeout", type=float, default=5)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args(argv)
    if not 5 <= args.iterations <= 50 or not 1 <= args.timeout <= 30:
        parser.error("iterations must be 5..50; timeout 1..30 seconds")
    if args.dry_run:
        print(f"DRY-RUN: {args.iterations} synthetic launches; no HID or files")
        return 0
    if args.exe is None or args.output is None:
        parser.error("--exe and --output are required")
    try:
        values = collect(
            args.exe.resolve(strict=True), args.output,
            args.iterations, args.timeout,
        )
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"FAIL: {type(error).__name__}", file=sys.stderr)
        return 1
    print(
        f"PASS: n={len(values)} p50={quantile(values, .50):.3f} ms "
        f"p95={quantile(values, .95):.3f} ms max={max(values):.3f} ms"
    )
    print("No HID, radio, CPU or owner-hardware performance measured.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
