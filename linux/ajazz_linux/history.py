"""Battery history: a small CSV file with every change of the charge.

One line is added only when a fresh charge differs from the last one
written for the same device, so the file stays small even when the
battery is checked every minute. Open it in any spreadsheet program.

Default place: ``~/.local/state/ajazz-linux/history.csv`` (or
``$XDG_STATE_HOME/ajazz-linux/history.csv`` when that is set).

Columns: ``time`` (local, ``YYYY-MM-DD HH:MM:SS``), ``device``,
``percent``.

:func:`write_state` keeps only the latest values in ``state.json`` next
to the history file, for desktop widgets (see ``plasma/`` folder):
``{"updated": "...", "updated_unix": ..., "valid_until": ...,
"readings": [{"label", "percent", "detail", "last_known"}, ...]}``.

``updated_unix`` and ``valid_until`` are seconds since 1970 (UTC). When
the clock passes ``valid_until``, the tray or daemon has stopped
writing (closed, crashed, computer asleep) and a widget must show the
values as out of date instead of as the current charge.
"""

from __future__ import annotations

import csv
import json
import os
import time
from datetime import datetime
from pathlib import Path
from typing import TYPE_CHECKING

from loguru import logger

if TYPE_CHECKING:  # only for type hints; avoids a circular import
    from ajazz_linux.daemon import Reading

HEADER = ("time", "device", "percent")

# The values in state.json stay valid for this many polls in a row,
# so one slow or skipped poll does not make the widget flicker gray.
VALID_POLLS = 3
# Extra seconds for the widget itself: it reads the file every 30 s.
WIDGET_GRACE_SECONDS = 60


def default_path() -> Path:
    """Return the standard location of the history file."""
    state = os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state"
    return Path(state) / "ajazz-linux" / "history.csv"


def state_path() -> Path:
    """Return the standard location of the latest-values file."""
    return default_path().with_name("state.json")


def write_state(readings: list[Reading], path: Path | None = None,
                poll_interval: float = 60.0) -> bool:
    """Save the latest values for widgets; ``True`` when written.

    The file is written under a temporary name and then renamed, so a
    widget never reads a half-written file.

    Args:
        readings: Values from the last poll.
        path: File to write; the standard ``state.json`` by default.
        poll_interval: Seconds until the next poll. It decides how long
            these values count as current (``valid_until``).
    """
    path = path or state_path()
    now = time.time()
    lifetime = VALID_POLLS * poll_interval + WIDGET_GRACE_SECONDS
    state = {"updated": f"{datetime.fromtimestamp(now):%Y-%m-%d %H:%M:%S}",
             "updated_unix": int(now),
             "valid_until": int(now + lifetime),
             "readings": [item.to_dict() for item in readings]}
    temporary = path.with_suffix(".tmp")
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        temporary.write_text(json.dumps(state, indent=2), encoding="utf-8")
        temporary.replace(path)
    except OSError as error:
        logger.warning("State not saved to {}: {}", path, error)
        return False
    return True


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
