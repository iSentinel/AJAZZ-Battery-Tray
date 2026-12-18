"""Automatic updates from GitHub releases.

How it works:

1. Ask GitHub for the list of releases and pick one newer than this
   version (a beta version also follows beta releases, a stable one
   only stable releases).
2. When the program was installed from the ``.deb`` package, download
   the new ``.deb`` and ``ajazz-linux-SHA256SUMS`` from that release and
   compare the SHA-256 sums. A wrong sum deletes the file.
3. Only after the user agrees, install the package with
   ``pkexec apt-get install`` (the desktop asks for the password) and
   start the program again.

Other installs (pip, Arch package, Flatpak) only get a notice with the
release page, because their own package tools update them.
"""

import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import urllib.request
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import quote, urlparse

from loguru import logger

from ajazz_linux import __version__

REPOSITORY = "https://github.com/iSentinel/AJAZZ-Battery-Tray"
RELEASES_API = ("https://api.github.com/repos/iSentinel/AJAZZ-Battery-Tray"
                "/releases?per_page=100")
CHECKSUM_FILE = "ajazz-linux-SHA256SUMS"
# The package lands here when installed from the .deb file.
DEB_PACKAGE_DIR = Path("/usr/lib/python3/dist-packages/ajazz_linux")
# GitHub sends release downloads through these hosts.
TRUSTED_HOSTS = {"github.com", "api.github.com",
                 "objects.githubusercontent.com",
                 "release-assets.githubusercontent.com"}
MAX_LIST_BYTES = 2 * 1024 * 1024
MAX_PACKAGE_BYTES = 50 * 1024 * 1024
_TAG = re.compile(r"v?(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)"
                  r"(?:-beta\.([1-9]\d*))?")
_PYTHON_VERSION = re.compile(r"(\d+)\.(\d+)\.(\d+)(?:b(\d+))?")
_DEB_NAME = re.compile(r"ajazz-linux_[0-9A-Za-z.+~-]+_all\.deb")

Version = tuple[int, int, int, int | None]


class UpdateError(Exception):
    """Any problem while checking, downloading or installing."""


@dataclass(frozen=True)
class Update:
    """A newer release; ``package`` is the verified ``.deb`` or None."""

    tag: str
    package: Path | None

    @property
    def page(self) -> str:
        """Web page of this release."""
        return f"{REPOSITORY}/releases/tag/{quote(self.tag)}"


def parse_tag(tag: str) -> Version | None:
    """Turn ``v0.4.0-beta.1`` into ``(0, 4, 0, 1)``; else None."""
    match = _TAG.fullmatch(tag) if len(tag) <= 80 else None
    if not match:
        return None
    major, minor, patch, beta = match.groups()
    return int(major), int(minor), int(patch), int(beta) if beta else None


def installed_tag(version: str = __version__) -> str:
    """Turn the Python version ``0.4.0b1`` into the tag ``v0.4.0-beta.1``."""
    match = _PYTHON_VERSION.fullmatch(version)
    if not match:
        raise UpdateError(f"Unsupported program version: {version!r}")
    major, minor, patch, beta = match.groups()
    tag = f"v{major}.{minor}.{patch}"
    return f"{tag}-beta.{beta}" if beta else tag


def sort_key(version: Version) -> tuple[int, int, int, int, int]:
    """Order versions; stable is newer than any beta of the same number."""
    major, minor, patch, beta = version
    return major, minor, patch, 1 if beta is None else 0, beta or 0


def newest_tag(installed: Version, releases: list) -> str | None:
    """Pick the newest published release above ``installed``.

    Drafts, unknown tag formats (for example ``-highsierra.1``) and,
    for a stable version, beta or pre-release entries are skipped.
    """
    follow_beta = installed[3] is not None
    best: tuple[str, Version] | None = None
    for release in releases:
        tag = release.get("tag_name") if isinstance(release, dict) else None
        version = parse_tag(tag) if isinstance(tag, str) else None
        if version is None or release.get("draft") is not False:
            continue
        if version[3] is not None:
            allowed = follow_beta
        else:
            allowed = not release.get("prerelease")
        better = best is None or sort_key(version) > sort_key(best[1])
        if allowed and sort_key(version) > sort_key(installed) and better:
            best = (tag, version)
    return best[0] if best else None


def package_entry(checksums: str) -> tuple[str, str] | None:
    """Find ``(file name, sha256)`` of the ``.deb`` in a SHA256SUMS text."""
    for line in checksums.splitlines():
        parts = line.split()
        if len(parts) != 2:
            continue
        digest, name = parts[0].lower(), parts[1].lstrip("*")
        if _DEB_NAME.fullmatch(name) and re.fullmatch(r"[0-9a-f]{64}",
                                                      digest):
            return name, digest
    return None


def download_url(tag: str, file_name: str) -> str:
    """Build the download address locally instead of trusting server data."""
    if parse_tag(tag) is None:
        raise UpdateError(f"Unsupported release tag: {tag!r}")
    return f"{REPOSITORY}/releases/download/{quote(tag)}/{quote(file_name)}"


def is_trusted(url: str) -> bool:
    """True for encrypted addresses on GitHub hosts only."""
    parsed = urlparse(url)
    return parsed.scheme == "https" and parsed.hostname in TRUSTED_HOSTS


def fetch(url: str, limit: int) -> bytes:
    """Download ``url``; refuse answers above ``limit`` or outside GitHub."""
    request = urllib.request.Request(url, headers={
        "User-Agent": "ajazz-linux-updater/1.0",
        "Accept": "application/vnd.github+json, application/octet-stream"})
    with urllib.request.urlopen(request, timeout=60) as response:
        # After redirects the final address must still belong to GitHub.
        if not is_trusted(response.geturl()):
            raise UpdateError("Download was redirected to an unknown host.")
        data = response.read(limit + 1)
    if len(data) > limit:
        raise UpdateError("Download exceeds size limit.")
    return data


def installed_from_deb() -> bool:
    """True when this program runs from the ``.deb`` package."""
    here = Path(__file__).resolve().parent
    return here == DEB_PACKAGE_DIR and all(
        shutil.which(tool) for tool in ("pkexec", "apt-get"))


def cache_dir() -> Path:
    """Folder for downloaded packages (follows ``XDG_CACHE_HOME``)."""
    base = os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache"
    return Path(base) / "ajazz-linux" / "updates"


def download_package(tag: str) -> Path:
    """Download the new ``.deb`` and check it against the release sums."""
    sums = fetch(download_url(tag, CHECKSUM_FILE), 64 * 1024)
    entry = package_entry(sums.decode("ascii", "replace"))
    if entry is None:
        raise UpdateError("No .deb package listed in the checksum file.")
    name, digest = entry
    data = fetch(download_url(tag, name), MAX_PACKAGE_BYTES)
    if hashlib.sha256(data).hexdigest() != digest:
        raise UpdateError("Downloaded package does not match its checksum.")
    folder = cache_dir()
    folder.mkdir(parents=True, exist_ok=True)
    path = folder / name
    path.write_bytes(data)
    logger.info("Update {} downloaded and verified: {}", tag, path)
    return path


def check() -> Update | None:
    """Look for a newer release; download it when it can be installed."""
    installed = parse_tag(installed_tag())
    releases = json.loads(fetch(RELEASES_API, MAX_LIST_BYTES))
    if not isinstance(releases, list):
        raise UpdateError("Invalid release list.")
    tag = newest_tag(installed, releases)
    if tag is None:
        return None
    package = download_package(tag) if installed_from_deb() else None
    return Update(tag, package)


def install_and_restart(package: Path) -> None:
    """Install the verified package, then start this program again.

    ``pkexec`` shows the desktop password dialog. Does not return when
    the update succeeds; raises :class:`UpdateError` otherwise.
    """
    result = subprocess.run(
        ["pkexec", "apt-get", "install", "-y", str(package)], check=False)
    if result.returncode != 0:
        raise UpdateError(f"Package install failed ({result.returncode}).")
    logger.info("Update installed; restarting")
    # Start the same command line again with the new program files.
    os.execv(sys.executable, [sys.executable, *sys.argv])
