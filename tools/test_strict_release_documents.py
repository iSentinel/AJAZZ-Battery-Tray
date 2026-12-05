"""Qualify strict release document parsers without changing pinned evidence."""

from io import BytesIO
import unittest
import zipfile

from build_product_notice_sbom import encode, lifecycle
from run_offline_qa import parse_evidence_json
from test_build_product_notice_sbom import records
from test_verify_installer_candidate import SOURCE, artifact
from test_verify_uninstaller_evidence import evidence
from validate_scoped_sbom_schema import LIMIT, document
from verify_installer_candidate import manifest
from verify_uninstaller_evidence import MANIFEST, validate_manifest

BOM = b'\xef\xbb\xbf'


class StrictReleaseDocuments(unittest.TestCase):
    """Preserve accepted BOM encoding while rejecting ambiguous JSON."""

    def test_shared_and_sbom_parser(self) -> None:
        """Keep default BOM policy and enforce strict bounded SBOM objects."""
        self.assertEqual(document(BOM + b'{"value":1}'), {'value': 1})
        self.assertEqual(parse_evidence_json(BOM + b'{}', allow_bom=True), {})
        with self.assertRaises(ValueError):
            parse_evidence_json(BOM + b'{}')
        raw = BOM + b'{}' + b' ' * (LIMIT - 5)
        self.assertEqual(document(raw), {})
        with self.assertRaises(ValueError):
            document(raw + b' ')
        for invalid in (b'{"a":1,"\\u0061":2}', b'{"a":NaN}', b'{"a":Infinity}',
                        b'{"a":' + b'[' * 64 + b']' * 64 + b'}', b'[]'):
            with self.assertRaises(ValueError):
                document(invalid)

    def test_lifecycle_parser(self) -> None:
        """Preserve the lifecycle byte limit and accepted BOM encoding."""
        clean, _ = records()
        raw = BOM + encode(clean)
        self.assertEqual(lifecycle(raw), clean)
        padded = raw + b' ' * (65536 - len(raw))
        self.assertEqual(lifecycle(padded), clean)
        with self.assertRaises(ValueError):
            lifecycle(padded + b' ')
        for invalid in (b'{"x":NaN}', b'{"x":1,"x":2}',
                        b'{"x":' + b'[' * 64 + b']' * 64 + b'}'):
            with self.assertRaises(ValueError):
                lifecycle(invalid)

    def test_installer_and_uninstaller_manifests(self) -> None:
        """Check exact manifests, raw extent and strict parsing before binding."""
        with zipfile.ZipFile(BytesIO(artifact())) as archive:
            candidate_raw = archive.read('candidate.json')
        candidate = manifest(candidate_raw, SOURCE)
        with zipfile.ZipFile(BytesIO(evidence())) as archive:
            uninstaller_raw = archive.read(MANIFEST)
        for raw, parser in ((candidate_raw, lambda value: manifest(value, SOURCE)),
                            (uninstaller_raw, lambda value: validate_manifest(value, candidate))):
            self.assertEqual(parser(BOM + raw), parser(raw))
            padded = BOM + raw + b' ' * (65536 - len(raw) - len(BOM))
            self.assertEqual(parser(padded), parser(raw))
            with self.assertRaises(ValueError):
                parser(padded + b' ')
            for invalid in (b'{"schema":"wrong",' + raw.lstrip()[1:],
                            b'{"x":NaN}', b'{"x":' + b'[' * 64 + b']' * 64 + b'}'):
                with self.assertRaises(ValueError):
                    parser(invalid)


if __name__ == '__main__':
    unittest.main()
