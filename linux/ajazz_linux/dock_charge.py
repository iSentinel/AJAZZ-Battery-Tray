"""Show the mouse charge on the 8K dock screen when it gets low.

Normally the dock shows its own date and time. This is turned on only
with the ``--dock-charge`` option of the ``daemon`` and ``tray``
commands, because it changes what the dock shows.

Rules (checked after every battery reading):

* At 25% or less the dock gets a large "NN%": yellow, or red at 10%
  and less. The picture is sent again only when the number changes.
* When the charge is back above 25% (the mouse was charged), the
  picture is erased.

Limit for now: erasing gives a black screen, the same as "erase" in
the official program. The command that brings back the dock's date
and time is not known yet; once it is, :meth:`ChargeDisplay._restore`
is the one place to change.
"""

from __future__ import annotations

from typing import TYPE_CHECKING

from ajazz_linux import screen

if TYPE_CHECKING:  # only for type hints; avoids a circular import
    from ajazz_linux.daemon import Reading

# Charge (percent) at which the number appears on the dock.
LOW_CHARGE = 25
# Charge (percent) at which the number turns red.
CRITICAL_CHARGE = 10
YELLOW, RED, BLACK = "FFC000", "FF2020", "000000"
# One font dot is 4 x 4 pixels; three characters are then 68 x 28.
SCALE = 4
# Top left corner that centers 68 x 28 on the 128 x 128 screen.
TOP, LEFT = 50, 30


def charge_messages(percent: int) -> list[bytes]:
    """Return the upload that shows ``percent`` in the screen center.

    The text is always three characters wide (" 9%", "25%"), so every
    picture covers the same rectangle and fully replaces the last one.
    """
    color = RED if percent <= CRITICAL_CHARGE else YELLOW
    text = f"{percent:>2}%"
    width, height, pixels = screen.render_text(text, SCALE, color, BLACK)
    return screen.build_messages(TOP, LEFT, width, height, pixels)


class ChargeDisplay:
    """Keep the dock screen in step with a low mouse charge."""

    def __init__(self) -> None:
        """Start with nothing shown on any dock."""
        # Dock device file -> percent currently on its screen.
        self._shown: dict[str, int] = {}

    def update(self, readings: list[Reading]) -> None:
        """Show, refresh or erase the charge after one polling round.

        Only fresh values read through the 2.4 GHz dock are used; a
        sleeping mouse is skipped, since the dock then shows its own
        screen anyway.
        """
        for item in readings:
            if item.dock is None or item.percent is None:
                continue
            node = str(item.dock.node)
            if item.percent > LOW_CHARGE:
                self._restore(item, node)
            elif self._shown.get(node) != item.percent:
                if screen.show(item.dock, charge_messages(item.percent)):
                    self._shown[node] = item.percent

    def _restore(self, item: Reading, node: str) -> None:
        """Remove our number from the dock once the charge is fine."""
        if node not in self._shown:
            return
        if screen.show(item.dock, screen.build_clear_messages()):
            del self._shown[node]
