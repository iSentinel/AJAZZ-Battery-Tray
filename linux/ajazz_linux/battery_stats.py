"""Numbers drawn from the battery history file (see :mod:`history`).

* :func:`read_history` loads the CSV file.
* :func:`time_left` guesses how many hours the charge will last, from
  the speed it dropped since the mouse was last charged.
* :func:`since` keeps only recent points, e.g. the last 7 days for the
  chart in the application window.
"""

from __future__ import annotations

import csv
from dataclasses import dataclass
from datetime import datetime, timedelta
from pathlib import Path

from loguru import logger

from ajazz_linux import history

# Fewer percent or hours than this give a guess that is mostly noise.
MIN_DROP_PERCENT = 2
MIN_HOURS = 0.25


@dataclass(frozen=True)
class Point:
    """One line of the history file."""

    time: datetime
    device: str
    percent: int


def read_history(path: Path | None = None) -> list[Point]:
    """Return every readable line of the history file, oldest first.

    A missing file gives an empty list; broken lines are skipped.
    """
    path = path or history.default_path()
    try:
        with path.open(newline="", encoding="utf-8",
                       errors="replace") as file:
            rows = list(csv.DictReader(file))
    except (OSError, csv.Error) as error:
        logger.debug("No battery history at {}: {}", path, error)
        return []
    points = []
    for row in rows:
        try:
            moment = datetime.strptime(row["time"], "%Y-%m-%d %H:%M:%S")
            percent = int(row["percent"])
            device = row["device"]
            if device and "\ufffd" not in device and 0 <= percent <= 100:
                points.append(Point(moment, device, percent))
        except (KeyError, TypeError, ValueError):
            continue
    return points


def since(points: list[Point], start: datetime) -> list[Point]:
    """Return the points from ``start`` on."""
    return [point for point in points if point.time >= start]


def last_week(points: list[Point], now: datetime | None = None) -> list[Point]:
    """Return the points of the last 7 days."""
    return since(points, (now or datetime.now()) - timedelta(days=7))


def time_left(points: list[Point], device: str) -> float | None:
    """Guess the hours until ``device`` is empty, or ``None``.

    Uses the points since the charge last went up (the last charging),
    so a fresh charge does not mix with the previous one.
    """
    own = [point for point in points if point.device == device]
    if not own:
        return None
    start = len(own) - 1
    while start > 0 and own[start - 1].percent >= own[start].percent:
        start -= 1
    first, last = own[start], own[-1]
    drop = first.percent - last.percent
    hours = (last.time - first.time).total_seconds() / 3600
    if drop < MIN_DROP_PERCENT or hours < MIN_HOURS:
        return None
    return last.percent * hours / drop
