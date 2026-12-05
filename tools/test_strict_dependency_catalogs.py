"""Exercise strict JSON for dependency inventories and native catalogs."""

import hashlib
from io import BytesIO
import json
from pathlib import Path
import tempfile
import unittest
import zipfile

from compare_inno_compiler import ENTRY, inventory as compiler_inventory
from inventory_dotnet_components import deps_document
from inventory_nuget_assets import inventory as assets_inventory
from run_offline_qa import MAX_EVIDENCE
from test_compare_inno_compiler import CANDIDATE, archive, fixture as compiler_fixture
from test_inventory_dotnet_components import fixture as deps_fixture
from test_inventory_nuget_assets import fixture as assets_fixture
from verify_apple_group_catalog import REFERENCE as APPLE, catalog as apple_catalog
from verify_dashboard_group_catalog import REFERENCE as DASHBOARD, catalog as dashboard_catalog
from verify_windows_assertion_catalog import REFERENCE as WINDOWS, catalog as windows_catalog

BOM = b'\xef\xbb\xbf'


def invalid_objects(raw: bytes) -> list[bytes]:
    """Add fields previously ignored or silently replaced by permissive parsers."""
    return [b'{"canary":NaN,' + raw.lstrip()[1:],
            b'{"canary":Infinity,' + raw.lstrip()[1:],
            b'{"canary":1,"\\u0063anary":2,' + raw.lstrip()[1:],
            b'{"canary":' + b'[' * 64 + b']' * 64 + b',' + raw.lstrip()[1:]]


def compiler_zip(raw: bytes) -> bytes:
    """Package exact synthetic compiler metadata without executable content."""
    out = BytesIO()
    with zipfile.ZipFile(out, 'w') as z:
        z.writestr(ENTRY, raw)
    return out.getvalue()


class StrictDependencyCatalogs(unittest.TestCase):
    """Keep reviewed native references and dependency semantics unchanged."""

    def test_assets_json_and_extent(self) -> None:
        """Keep original byte hashing and reject ambiguous discarded fields."""
        raw = json.dumps(assets_fixture()).encode()
        value = assets_inventory(raw)
        bom_value = assets_inventory(BOM + raw)
        self.assertEqual(bom_value['assets_sha256'], hashlib.sha256(BOM + raw).hexdigest())
        self.assertEqual(bom_value['targets'], value['targets'])
        padded = raw + b' ' * (MAX_EVIDENCE - len(raw))
        self.assertEqual(assets_inventory(padded)['targets'], value['targets'])
        for invalid in (*invalid_objects(raw), padded + b' ', b'[]'):
            with self.assertRaises(ValueError):
                assets_inventory(invalid)

    def test_embedded_deps_json(self) -> None:
        """Read only the reviewed dependency record and enforce strict syntax."""
        deps, _ = deps_fixture()
        raw = json.dumps(deps).encode()
        for valid in (raw, BOM + raw):
            files = [{'type': 'deps', 'offset': 1, 'size': len(valid)}]
            self.assertEqual(deps_document(b'x' + valid + b'y', files), deps)
        for invalid in (*invalid_objects(raw), b'[]', b' ' * (MAX_EVIDENCE + 1)):
            files = [{'type': 'deps', 'offset': 0, 'size': len(invalid)}]
            with self.assertRaises(ValueError):
                deps_document(invalid, files)

    def test_compiler_inventory_json(self) -> None:
        """Keep ZIP member bounds and candidate binding with optional BOM."""
        with tempfile.TemporaryDirectory() as temp:
            rows = compiler_fixture(Path(temp))
            with zipfile.ZipFile(BytesIO(archive(rows))) as z:
                raw = z.read(ENTRY)
        for valid in (raw, BOM + raw, raw + b' ' * (65536 - len(raw))):
            data = compiler_zip(valid)
            self.assertEqual(compiler_inventory(data, hashlib.sha256(data).hexdigest(), CANDIDATE), rows)
        for invalid in (*invalid_objects(raw), raw + b' ' * (65537 - len(raw)), b'[]'):
            data = compiler_zip(invalid)
            with self.assertRaises(ValueError):
                compiler_inventory(data, hashlib.sha256(data).hexdigest(), CANDIDATE)

    def test_native_catalog_json(self) -> None:
        """Reject duplicate schema fields and other invalid JSON in all catalogs."""
        pairs = ((WINDOWS, windows_catalog), (DASHBOARD, dashboard_catalog),
                 (APPLE, lambda raw: apple_catalog(raw, 'universal')),
                 (APPLE, lambda raw: apple_catalog(raw, 'high-sierra')))
        for path, parser in pairs:
            raw = path.read_bytes()
            self.assertEqual(parser(BOM + raw), parser(raw))
            duplicate = b'{"schema":"invalid",' + raw.lstrip()[1:]
            for invalid in (*invalid_objects(raw), duplicate, b'[]'):
                with self.subTest(path=path.name), self.assertRaises(ValueError):
                    parser(invalid)


if __name__ == '__main__':
    unittest.main()
