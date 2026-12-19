"""Computer load for the dock screen: processor, memory, temperature.

Values come from files the Linux kernel provides, so nothing extra has
to be installed:

* ``/proc/stat`` - processor time; two readings a moment apart give
  the share of time the processor was busy;
* ``/proc/meminfo`` - total and available memory;
* ``/sys/class/thermal/thermal_zone*/temp`` - temperatures in
  thousandths of a degree; the highest one is used.
"""

import time
from pathlib import Path

PROC = Path("/proc")
THERMAL = Path("/sys/class/thermal")


def _cpu_times(proc: Path) -> tuple[int, int]:
    """Return ``(idle, total)`` processor time from ``/proc/stat``."""
    first_line = (proc / "stat").read_text().splitlines()[0]
    values = [int(value) for value in first_line.split()[1:]]
    idle = values[3] + (values[4] if len(values) > 4 else 0)  # + iowait
    return idle, sum(values)


def cpu_percent(proc: Path = PROC, pause: float = 0.5) -> int:
    """Return how busy the processor was during ``pause`` seconds."""
    idle_before, total_before = _cpu_times(proc)
    time.sleep(pause)
    idle_after, total_after = _cpu_times(proc)
    total = total_after - total_before
    if total <= 0:
        return 0
    return round(100 * (total - (idle_after - idle_before)) / total)


def memory_percent(proc: Path = PROC) -> int:
    """Return the share of memory in use (not counting reusable cache)."""
    values = {}
    for line in (proc / "meminfo").read_text().splitlines():
        name, _, rest = line.partition(":")
        values[name] = int(rest.split()[0])
    total = values["MemTotal"]
    return round(100 * (total - values["MemAvailable"]) / total)


def temperature(thermal: Path = THERMAL) -> int | None:
    """Return the highest temperature in degrees, or ``None`` if unknown."""
    readings = []
    for path in thermal.glob("thermal_zone*/temp"):
        try:
            readings.append(int(path.read_text()) // 1000)
        except (OSError, ValueError):
            continue
    return max(readings, default=None)


def stats_text(proc: Path = PROC, thermal: Path = THERMAL,
               pause: float = 0.5) -> str:
    """Return three lines for the dock, e.g. ``"CPU  12%\\nRAM  40%..."``."""
    heat = temperature(thermal)
    lines = [f"CPU {cpu_percent(proc, pause):>3}%",
             f"RAM {memory_percent(proc):>3}%",
             f"TEMP{heat:>3}°" if heat is not None else "TEMP  -"]
    return "\n".join(lines)
