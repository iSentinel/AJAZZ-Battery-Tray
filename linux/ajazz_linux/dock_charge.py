"""Show the mouse charge on the 8K dock screen when it gets low.

Normally the dock shows its own date and time. The ``daemon`` and
``tray`` commands change that only when the charge is low (turn it off
with ``--no-dock-charge``):

* Below 10%: a red "NN%" stays on the dock all the time.
* From 10% to 25%: a yellow "NN%" appears for about a minute every
  10 minutes; in between the dock shows its date and time.
* Above 25% (the mouse was charged): date and time only.

A new picture is sent only when the number changes, because every
upload shows a short progress bar on the dock. Going back to the date
and time is the official program's "Clear Screen" message
(:func:`ajazz_linux.screen.show_clock`, progress bar of about 9 s).
"""

from __future__ import annotations

import time
from typing import TYPE_CHECKING, Callable

from ajazz_linux import screen
from ajazz_linux.hidraw import HidrawDevice

if TYPE_CHECKING:  # only for type hints; avoids a circular import
    from ajazz_linux.daemon import Reading

# Charge (percent) at and below which the number appears now and then.
LOW_CHARGE = 25
# Charge (percent) below which the number stays on the dock.
ALWAYS_BELOW = 10
# How long the number stays during the 10-25% range, in seconds.
SHOW_SECONDS = 60
# Time from one appearance to the next in the 10-25% range, in seconds.
PERIOD_SECONDS = 600
YELLOW, RED, BLACK = "FFC000", "FF2020", "000000"
# One font dot is 4 x 4 pixels; three characters are then 68 x 28.
SCALE = 4


def charge_messages(percent: int) -> list[bytes]:
    """Return the upload that shows ``percent`` in the screen center.

    The text is always three characters wide (" 9%", "25%"), so every
    picture covers the same rectangle and fully replaces the last one.
    """
    color = RED if percent < ALWAYS_BELOW else YELLOW
    text = f"{percent:>2}%"
    return screen.build_centered(
        *screen.render_text(text, SCALE, color, BLACK))


class ChargeDisplay:
    """Keep the dock screen in step with a low mouse charge."""

    def __init__(self, clock: Callable[[], float] = time.monotonic) -> None:
        """Start with nothing shown; ``clock`` is replaceable in tests."""
        self._clock = clock
        # Dock device file -> percent currently on its screen.
        self._shown: dict[str, int] = {}
        # Dock device file -> when the number last appeared.
        self._started: dict[str, float] = {}
        # Dock device file -> device, to bring back the clock on stop().
        self._devices: dict[str, HidrawDevice] = {}

    def update(self, readings: list[Reading]) -> None:
        """Show, refresh or remove the charge after one polling round.

        Only fresh values read through the 2.4 GHz dock are used; a
        sleeping mouse is skipped, since the dock then shows its own
        screen anyway.
        """
        for item in readings:
            if item.dock is not None and item.percent is not None:
                self._update_one(item.dock, item.percent)

    def _update_one(self, dock: HidrawDevice, percent: int) -> None:
        """Apply the rules from the module description to one dock."""
        node, now = str(dock.node), self._clock()
        if percent < ALWAYS_BELOW:
            self._show(dock, node, percent, now)
        elif percent <= LOW_CHARGE and self._is_show_time(node, now):
            self._show(dock, node, percent, now)
        else:
            self._restore(dock, node)
            if percent > LOW_CHARGE:
                # Charged: show at once the next time it gets low.
                self._started.pop(node, None)

    def _is_show_time(self, node: str, now: float) -> bool:
        """Return ``True`` inside the "show" minute of each 10 minutes."""
        started = self._started.get(node)
        if started is None:
            return True
        if node in self._shown:
            return now - started < SHOW_SECONDS
        return now - started >= PERIOD_SECONDS

    def _show(self, dock: HidrawDevice, node: str, percent: int,
              now: float) -> None:
        """Send the number unless the same one is already on the dock."""
        if self._shown.get(node) == percent:
            return
        if node not in self._shown:
            self._started[node] = now
        if screen.show(dock, charge_messages(percent)):
            self._shown[node] = percent
            self._devices[node] = dock

    def stop(self) -> None:
        """Bring back the date and time wherever our number is shown.

        Used when the user turns this feature off.
        """
        for node in list(self._shown):
            self._restore(self._devices[node], node)

    def _restore(self, dock: HidrawDevice, node: str) -> None:
        """Bring back the dock's date and time if our number is shown."""
        if node in self._shown and screen.show_clock(dock):
            del self._shown[node]
