"""Automatic updates from GitHub releases.

How it works:

1. Ask GitHub for the list of releases and pick one newer than this
   version (a beta version also follows beta releases, a stable one
   only stable releases).
2. When the program was installed from the ``.deb`` package and a
   release key is installed, download the new ``.deb``,
   ``ajazz-linux-SHA256SUMS`` and its signature ``.sig`` into a new
   private folder and compare the SHA-256 sum (an early check only).
3. Only after the user agrees, ``pkexec`` (the desktop asks for the
   password) runs the fixed helper :data:`HELPER`, installed by the
   package and owned by root. As root it checks the signature against
   the release key, the SHA-256, package name, version and that the
   version is newer, and only then calls ``apt-get``. See
   ``packaging/install-update``.
4. The program starts again with the new version.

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
import tempfile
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
SIGNATURE_FILE = "ajazz-linux-SHA256SUMS.sig"
# Installed by the .deb package and owned by root.
HELPER = Path("/usr/libexec/ajazz-linux/install-update")
RELEASE_SIGNERS = Path("/usr/share/ajazz-linux/release-signers")

Version = tuple[int, int, int, int | None]


class UpdateError(Exception):
    """Any problem while checking, downloading or installing."""


@dataclass(frozen=True)
class Update:
    """A newer release.

    ``package`` is the downloaded ``.deb`` (None when this install
    cannot update itself). The checksum list and its signature lie in
    the same folder.
    """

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


def python_version(tag: str) -> str:
    """Turn the tag ``v0.4.0-beta.1`` into the package version ``0.4.0b1``."""
    version = parse_tag(tag)
    if version is None:
        raise UpdateError(f"Unsupported release tag: {tag!r}")
    major, minor, patch, beta = version
    return f"{major}.{minor}.{patch}" + (f"b{beta}" if beta else "")


def package_name(tag: str) -> str:
    """The only ``.deb`` file name accepted for release ``tag``."""
    return f"ajazz-linux_{python_version(tag)}_all.deb"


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


def package_hash(checksums: str, name: str) -> str | None:
    """Return the SHA-256 listed for file ``name`` in a SHA256SUMS text."""
    found = [parts[0].lower() for parts in map(str.split,
                                               checksums.splitlines())
             if len(parts) == 2 and parts[1].lstrip("*") == name]
    if len(found) != 1 or not re.fullmatch(r"[0-9a-f]{64}", found[0]):
        return None
    return found[0]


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


def has_release_key(path: Path = RELEASE_SIGNERS) -> bool:
    """True when the signer file holds at least one key line."""
    try:
        lines = path.read_text(encoding="ascii").splitlines()
    except (OSError, UnicodeDecodeError):
        return False
    return any(line.strip() and not line.startswith("#") for line in lines)


def installed_from_deb() -> bool:
    """True when this ``.deb`` install can update itself.

    Needs the package's own folder, the root helper, ``pkexec`` and a
    release key; otherwise the tray only shows a notice.
    """
    here = Path(__file__).resolve().parent
    return (here == DEB_PACKAGE_DIR and HELPER.is_file()
            and shutil.which("pkexec") is not None and has_release_key())


def cache_dir() -> Path:
    """Folder for downloaded packages (follows ``XDG_CACHE_HOME``)."""
    base = os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache"
    return Path(base) / "ajazz-linux" / "updates"


def download_package(tag: str) -> Update:
    """Download the new ``.deb`` and check it against the release sums.

    The file is saved in a new folder with a random name that only this
    user can open.
    """
    name = package_name(tag)
    sums = fetch(download_url(tag, CHECKSUM_FILE), 64 * 1024)
    signature = fetch(download_url(tag, SIGNATURE_FILE), 4096)
    digest = package_hash(sums.decode("ascii", "replace"), name)
    if digest is None:
        raise UpdateError(f"{name} is not listed in the checksum file.")
    data = fetch(download_url(tag, name), MAX_PACKAGE_BYTES)
    if hashlib.sha256(data).hexdigest() != digest:
        raise UpdateError("Downloaded package does not match its checksum.")
    cache_dir().mkdir(parents=True, exist_ok=True)
    folder = Path(tempfile.mkdtemp(prefix="update-", dir=cache_dir()))
    (folder / CHECKSUM_FILE).write_bytes(sums)
    (folder / SIGNATURE_FILE).write_bytes(signature)
    path = folder / name
    path.write_bytes(data)
    logger.info("Update {} downloaded: {}", tag, path)
    return Update(tag, path)


def discard(update: Update) -> None:
    """Delete the downloaded package and its folder (after "No" or failure)."""
    if update.package is not None:
        shutil.rmtree(update.package.parent, ignore_errors=True)


def check() -> Update | None:
    """Look for a newer release; download it when it can be installed."""
    installed = parse_tag(installed_tag())
    releases = json.loads(fetch(RELEASES_API, MAX_LIST_BYTES))
    if not isinstance(releases, list):
        raise UpdateError("Invalid release list.")
    tag = newest_tag(installed, releases)
    if tag is None:
        return None
    return download_package(tag) if installed_from_deb() else Update(tag, None)


def install_command(update: Update) -> list[str]:
    """Run the fixed root helper on the downloaded files."""
    folder = update.package.parent
    return ["pkexec", str(HELPER), str(update.package),
            str(folder / CHECKSUM_FILE), str(folder / SIGNATURE_FILE),
            update.tag]


def install_and_restart(update: Update) -> None:
    """Install the verified package, then start this program again.

    ``pkexec`` shows the desktop password dialog. Does not return when
    the update succeeds; raises :class:`UpdateError` otherwise (the
    installed version stays as it was).
    """
    try:
        result = subprocess.run(install_command(update), check=False)
    finally:
        discard(update)
    if result.returncode != 0:
        raise UpdateError(f"Package install failed ({result.returncode}).")
    logger.info("Update installed; restarting")
    # Start the same command line again with the new program files.
    os.execv(sys.executable, [sys.executable, *sys.argv])
