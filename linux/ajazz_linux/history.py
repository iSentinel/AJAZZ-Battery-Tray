"""Battery history: a small CSV file with every change of the charge.

One line is added only when a fresh charge differs from the last one
written for the same device, so the file stays small even when the
battery is checked every minute. Open it in any spreadsheet program.

Default place: ``~/.local/state/ajazz-linux/history.csv`` (or
``$XDG_STATE_HOME/ajazz-linux/history.csv`` when that is set).

Columns: ``time`` (local, ``YYYY-MM-DD HH:MM:SS``), ``device``,
``percent``.
"""

from __future__ import annotations

import csv
import os
from datetime import datetime
from pathlib import Path
from typing import TYPE_CHECKING

from loguru import logger

if TYPE_CHECKING:  # only for type hints; avoids a circular import
    from ajazz_linux.daemon import Reading

HEADER = ("time", "device", "percent")


def default_path() -> Path:
    """Return the standard location of the history file."""
    state = os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state"
    return Path(state) / "ajazz-linux" / "history.csv"


class BatteryHistory:
    """Append charge changes to a CSV file."""

    def __init__(self, path: Path | None = None) -> None:
        """Remember where to write; nothing is written yet."""
        self.path = path or default_path()
        self._last: dict[str, int] = {}

    def record(self, readings: list[Reading],
               moment: datetime | None = None) -> int:
        """Write the fresh charges that changed; return lines written.

        Errors (for example a read-only disk) are logged, never raised,
        so the battery display keeps working.
        """
        stamp = f"{moment or datetime.now():%Y-%m-%d %H:%M:%S}"
        rows = [(stamp, item.label, item.percent) for item in readings
                if item.percent is not None
                and self._last.get(item.label) != item.percent]
        if not rows:
            return 0
        try:
            self._append(rows)
        except OSError as error:
            logger.warning("History not saved to {}: {}", self.path, error)
            return 0
        for _stamp, label, percent in rows:
            self._last[label] = percent
        return len(rows)

    def _append(self, rows: list[tuple]) -> None:
        """Add ``rows`` to the file, writing the header to a new file."""
        self.path.parent.mkdir(parents=True, exist_ok=True)
        is_new = not self.path.exists()
        with self.path.open("a", newline="", encoding="utf-8") as file:
            writer = csv.writer(file)
            if is_new:
                writer.writerow(HEADER)
            writer.writerows(rows)
