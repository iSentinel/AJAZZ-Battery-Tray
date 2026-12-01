#!/usr/bin/env python3
"""Stage scoped Windows notice files from reviewed sources, without admission."""

import argparse
import hashlib
from io import StringIO
import json
import os
from pathlib import Path
import stat
import sys
import xml.etree.ElementTree as ET
import zipfile

from bounded_evidence import BoundedText
from inventory_dotnet_bundle import BundleError
from inventory_dotnet_pack_licenses import PACKS
from owned_staging import remove_created
from stage_dotnet_notices import collect
from run_offline_qa import read_bounded_file
from verify_windows_notice_transport import MAX_BYTES, safe_stat
from verify_windowsdesktop_provenance import read_local

ROOT = Path(__file__).resolve().parents[1]
REPO_PINS = {
    'LICENSE': '9b0d8bab09e6219fb516af7dd95357ef2cb6ebca5bddb94a7eb2f04501f6d336',
    'docs/third-party/inno-6.7.1/Inno-Setup-LICENSE.txt':
        '2e5346868c2a18434489824e11d65c3031620f792fefc415d05f19cd441abf5c',
    'docs/third-party/inno-6.7.1/Pascal-Script-LICENSE.txt':
        'a08799bb2385a3af99a9bbb7c746d0ad9ac7dd07be0fb1473f2f4d1dc3e11bd1',
    'docs/third-party/inno-6.7.1/LZMA-SDK-7zC.txt':
        'e5cc6089348474fc82631365932b1aa09df26a8cfc9f320bbb2509a7b3fc7a0c',
}
PACKAGE_NOTICES = {
    'host': {'license.txt', 'third-party-notices.txt'},
    'core': {'license.txt', 'third-party-notices.txt'},
    'desktop': {'license'},
    'sdk': set(),
}


def repository_notices(root: Path) -> dict[str, bytes]:
    """Read exact reviewed project and Inno notice bytes."""
    result = {}
    for name, sha in REPO_PINS.items():
        data = read_local(root / name)
        if hashlib.sha256(data).hexdigest() != sha:
            raise BundleError('Reviewed repository notice digest differs')
        dest = 'AJAZZ/LICENSE' if name == 'LICENSE' else 'Inno/' + Path(name).name
        result[dest] = data
    return result


def package_notices(packs: dict) -> tuple[dict[str, bytes], list[dict]]:
    """Revalidate all four packs, preserving names in separate directories."""
    if set(packs) != set(PACKS):
        raise BundleError('Expected four reviewed package inputs')
    result, evidence = {}, []
    for kind in PACKS:
        record, files = collect(packs[kind], kind)
        if ({name.casefold() for name in files} != PACKAGE_NOTICES[kind]
                or len(files) != len(PACKAGE_NOTICES[kind])):
            raise BundleError('Unexpected package notice set')
        for name, data in files.items():
            result[f'DotNet/{kind}/{name}'] = data
        evidence.append(record)
    return result, evidence


def manifest(files: dict[str, bytes], evidence: list[dict]) -> tuple[dict, bytes]:
    """Prepare the original LF-formatted manifest before creating output."""
    if len(files) != 9 or not all(files.values()) or sum(map(len, files.values())) >= MAX_BYTES:
        raise BundleError('Unexpected notice count or size')
    rows = [{'path': name, 'bytes': len(data), 'sha256': hashlib.sha256(data).hexdigest()}
            for name, data in sorted(files.items())]
    result = {'schema': 1, 'scope': 'reviewed Windows notice preparation only',
              'files': rows, 'packages': evidence,
              'distribution_compliance': 'NOT_VERIFIED',
              'sdk_terms': 'REVIEW_REQUIRED', 'windows_single_file_terms': 'REVIEW_REQUIRED',
              'transitive_inno_terms': 'REVIEW_REQUIRED', 'release_admission': 'NOT_VERIFIED'}
    buffer = StringIO()
    writer = BoundedText(buffer, MAX_BYTES - sum(map(len, files.values())))
    json.dump(result, writer, indent=2, sort_keys=True, allow_nan=False)
    writer.write('\n')
    return result, buffer.getvalue().encode('utf-8')


def owned_directory(path: Path, created: list) -> None:
    """Exclusively create and record a directory for scoped cleanup."""
    path.mkdir(mode=0o700, exist_ok=False)
    created.append((path, safe_stat(path), True))


def owned_file(path: Path, raw: bytes, created: list) -> None:
    """Exclusively write and flush a bounded payload before reread."""
    with path.open('xb') as stream:
        created.append((path, os.fstat(stream.fileno()), False))
        if stream.write(raw) != len(raw):
            raise OSError('Incomplete notice write')
        stream.flush()
        os.fsync(stream.fileno())


def verify_staged(output: Path, files: dict[str, bytes], directories: set[Path]) -> None:
    """Recheck every expected directory entry and all nine notice bytes."""
    paths = {output / name for name in files}
    for directory in directories:
        if not stat.S_ISDIR(safe_stat(directory).st_mode):
            raise BundleError('Staged notice directory changed')
        expected = {path for path in paths | directories if path.parent == directory}
        if set(directory.iterdir()) != expected:
            raise BundleError('Unexpected staged notice entry')
    for name, raw in sorted(files.items()):
        if read_bounded_file(output / name, len(raw)) != raw:
            raise BundleError('Staged notice bytes differ')


def publish_manifest(output: Path, raw: bytes, created: list) -> None:
    """Publish complete LF bytes atomically without replacing a destination."""
    temporary = output / '.manifest-staging'
    destination = output / 'manifest.json'
    owned_file(temporary, raw, created)
    if read_bounded_file(temporary, len(raw)) != raw:
        raise BundleError('Staged manifest bytes differ')
    identity = safe_stat(temporary)
    os.link(temporary, destination)
    created.append((destination, identity, False))
    temporary.unlink()
    if read_bounded_file(destination, len(raw)) != raw:
        raise BundleError('Published manifest bytes differ')


def stage(packs: dict, output: Path, root: Path = ROOT) -> dict:
    """Stage exact local bytes, publishing completion only after verification."""
    repo = repository_notices(root)
    package, evidence = package_notices(packs)
    files = repo | package
    result, raw = manifest(files, evidence)
    if output.exists() or output.is_symlink():
        raise BundleError('Output already exists')
    directories = {output} | {output / parent for name in files
                              for parent in Path(name).parents if parent != Path('.')}
    created = []
    try:
        for directory in sorted(directories, key=lambda path: (len(path.parts), str(path))):
            owned_directory(directory, created)
        for name, data in sorted(files.items()):
            owned_file(output / name, data, created)
        verify_staged(output, files, directories)
        publish_manifest(output, raw, created)
    except (OSError, ValueError, RuntimeError):
        for path, identity, directory_entry in reversed(created):
            remove_created(path, identity, directory_entry=directory_entry)
        raise
    return result


def main(argv: list[str] | None = None) -> int:
    """Prepare notices locally; never change or publish an installer."""
    parser = argparse.ArgumentParser(description=__doc__)
    for kind in PACKS:
        parser.add_argument('--' + kind, type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        stage({kind: read_local(getattr(args, kind)) for kind in PACKS}, args.output)
    except (OSError, ValueError, KeyError, RuntimeError, zipfile.BadZipFile, ET.ParseError):
        print('FAIL: scoped Windows notice staging', file=sys.stderr)
        return 2
    print('PASS: nine reviewed notices staged; distribution compliance not verified')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
