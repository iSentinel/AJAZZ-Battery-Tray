"""Decide when to warn about low battery or a lost connection.

:class:`AlertTracker` looks at each polling round and returns short
messages to show. It remembers what it already said, so the same
warning is not repeated every minute.

Rules:

* Low battery: one warning when the fresh charge drops to 50%, 25%
  or 10% (each level once). After the charge rises 5% above the last
  warned level (the mouse was charged), the lower warnings start
  over without a message.
* Fully charged: one message when the charge reaches 100% after
  being lower (the mouse was on the charger).
* Lost connection: one message when a device that was answering
  stops answering or disappears. A sleeping mouse still counts as
  connected, because the dock remembers its charge.
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from ajazz_linux.i18n import tr

if TYPE_CHECKING:  # only for type hints; avoids a circular import
    from ajazz_linux.daemon import Reading

# Charge levels (percent) that trigger a low-battery warning.
LOW_LEVELS = (50, 25, 10)
# How far above the last warned level the charge must rise before
# the warnings are reset.
RESET_MARGIN = 5


def _is_online(item: Reading) -> bool:
    """Return ``True`` when the device answered (fresh or asleep)."""
    return item.percent is not None or item.last_known is not None


class AlertTracker:
    """Turn polling rounds into low-battery and disconnect messages."""

    def __init__(self, levels: tuple[int, ...] = LOW_LEVELS) -> None:
        """Start with no warnings given and no device seen."""
        self._levels = sorted(levels)
        self._warned: dict[str, int] = {}
        self._online: set[str] = set()
        self._last: dict[str, int] = {}  # last fresh charge per device

    def check(self, readings: list[Reading]) -> list[str]:
        """Return the messages to show for this polling round."""
        messages = []
        for item in readings:
            # Both checks always run: each one remembers the new value.
            found = (self._low_battery(item), self._fully_charged(item))
            messages.extend(text for text in found if text)
        online = {item.label for item in readings if _is_online(item)}
        for label in sorted(self._online - online):
            messages.append(tr("connection lost", label=label))
        self._online = online
        return messages

    def _low_battery(self, item: Reading) -> str | None:
        """Return a warning when ``item`` reached a new low level."""
        if item.percent is None:
            return None
        reached = [level for level in self._levels if item.percent <= level]
        band = reached[0] if reached else None
        warned = self._warned.get(item.label)
        if warned is not None and item.percent >= warned + RESET_MARGIN:
            # Charged: forget the lower warnings quietly.
            self._remember(item.label, band)
            return None
        if band is None or (warned is not None and band >= warned):
            return None
        self._warned[item.label] = band
        return tr("battery low", label=item.label,
                  percent=item.percent)

    def _fully_charged(self, item: Reading) -> str | None:
        """Return a message when ``item`` just reached 100%."""
        if item.percent is None:
            return None
        before = self._last.get(item.label)
        self._last[item.label] = item.percent
        if item.percent == 100 and before is not None and before < 100:
            return tr("fully charged", label=item.label)
        return None

    def _remember(self, label: str, band: int | None) -> None:
        """Store the level already warned for ``label`` (or forget it)."""
        if band is None:
            self._warned.pop(label, None)
        else:
            self._warned[label] = band
