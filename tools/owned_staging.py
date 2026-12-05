"""Identity-scoped cleanup for exclusively created staging entries."""

import os
from pathlib import Path
import stat

from run_offline_qa import regular_evidence
from verify_windows_notice_transport import safe_stat


def remove_created(path: Path, identity: os.stat_result, *, directory_entry: bool) -> None:
    """Remove only an unchanged owned entry, never recurse or follow a link."""
    try:
        current = safe_stat(path)
        if (current.st_dev, current.st_ino) != (identity.st_dev, identity.st_ino):
            return
        if not current.st_ino:
            return
        if directory_entry and stat.S_ISDIR(current.st_mode):
            path.rmdir()
        elif not directory_entry and regular_evidence(current):
            path.unlink()
    except (OSError, ValueError, RuntimeError):
        pass
