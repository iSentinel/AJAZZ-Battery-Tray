"""User settings kept between runs (changed in the application window).

File: ``~/.config/ajazz-linux/settings.json`` (or under
``$XDG_CONFIG_HOME``). A missing or broken file means default values.

Settings:

* ``dock_charge`` - show a low charge on the dock screen (default on;
  the ``--no-dock-charge`` option turns it off for one run);
* ``icon_style`` - tray icon look: ``"number"`` (colored badge with the
  percent) or ``"battery"`` (battery outline filled to the charge);
* ``aula_l99`` - also read the AULA L99 keyboard through its 2.4 GHz
  dongle (default off; the ``--aula-l99`` option turns it on for one
  run).
"""

import json
import os
from dataclasses import asdict, dataclass, fields
from pathlib import Path

from loguru import logger

ICON_STYLES = ("number", "battery")


@dataclass
class Settings:
    """All settings with their default values."""

    dock_charge: bool = True
    icon_style: str = "number"
    aula_l99: bool = False


def default_path() -> Path:
    """Return the standard location of the settings file."""
    base = os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config"
    return Path(base) / "ajazz-linux" / "settings.json"


def load(path: Path | None = None) -> Settings:
    """Read the settings; unknown or wrong values keep their default."""
    path = path or default_path()
    try:
        stored = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return Settings()
    settings = Settings()
    for field in fields(Settings):
        value = stored.get(field.name) if isinstance(stored, dict) else None
        if isinstance(value, type(getattr(settings, field.name))):
            setattr(settings, field.name, value)
    if settings.icon_style not in ICON_STYLES:
        settings.icon_style = "number"
    return settings


def save(settings: Settings, path: Path | None = None) -> bool:
    """Write the settings; ``True`` when the file was written."""
    path = path or default_path()
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(asdict(settings), indent=2),
                        encoding="utf-8")
    except OSError as error:
        logger.warning("Settings not saved to {}: {}", path, error)
        return False
    return True
