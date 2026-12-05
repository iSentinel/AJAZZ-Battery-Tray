"""Exercise bounded document emission and fail-closed publication."""

from io import StringIO
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import xml.etree.ElementTree as ET

from bounded_evidence import BoundedText
from qa_unittest import Case, junit_tree, write_junit
from run_offline_qa import REQUIRED, publish_manifest, verify_inventory, verify_manifest, write_json


class BoundedEvidenceWriters(unittest.TestCase):
    """Preserve byte formatting, budgets and existing evidence."""

    def test_utf8_and_newlines(self) -> None:
        """Count UTF-8 and translated newline bytes, not codepoints."""
        buffer = StringIO()
        writer = BoundedText(buffer, 4, '\r\n')
        self.assertEqual(writer.write('é\n'), 2)
        self.assertEqual(writer.size, 4)
        with self.assertRaises(ValueError):
            writer.write('x')
        self.assertEqual(buffer.getvalue(), 'é\n')
        for limit in (0, -1, True):
            with self.assertRaises(ValueError):
                BoundedText(buffer, limit)

    def test_json_exact_budget_and_no_clobber(self) -> None:
        """Keep normal formatting and reject overflow before creating a file."""
        value = {'unicode': 'é', 'list': [1, 2]}
        expected = (json.dumps(value, indent=2, sort_keys=True) + '\n').replace(
            '\n', os.linesep).encode('utf-8')
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'qa.json'
            with self.assertRaises(ValueError):
                write_json(path, value, max_bytes=len(expected) - 1)
            self.assertFalse(path.exists())
            write_json(path, value, max_bytes=len(expected))
            self.assertEqual(path.read_bytes(), expected)
            with self.assertRaises(FileExistsError):
                write_json(path, {}, max_bytes=len(expected))
            self.assertEqual(path.read_bytes(), expected)

    def test_junit_exact_budget_and_no_clobber(self) -> None:
        """Retain the legacy XML bytes, including escaped Unicode case names."""
        cases = [Case('fixture.é<&', 'pass', 0.125)]
        expected = ET.tostring(junit_tree(cases), encoding='utf-8', xml_declaration=True)
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'junit.xml'
            with patch('qa_unittest.MAX_EVIDENCE', len(expected) - 1):
                with self.assertRaises(ValueError):
                    write_junit(cases, path)
            self.assertFalse(path.exists())
            with patch('qa_unittest.MAX_EVIDENCE', len(expected)):
                write_junit(cases, path)
                self.assertEqual(path.read_bytes(), expected)
                with self.assertRaises(FileExistsError):
                    write_junit(cases, path)
            self.assertEqual(path.read_bytes(), expected)

    def test_manifest_budget_and_atomic_publication(self) -> None:
        """Overflow leaves no completion marker and no temporary artifact."""
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in REQUIRED:
                (root / name).write_bytes(b'fixture')
            inventory = verify_inventory(root)
            with patch('run_offline_qa.MAX_EVIDENCE', 128), patch(
                    'run_offline_qa.verify_inventory', return_value=inventory):
                with self.assertRaisesRegex(ValueError, 'Document exceeds byte budget'):
                    publish_manifest(root)
            self.assertEqual(set(p.name for p in root.iterdir()), set(REQUIRED))
            publish_manifest(root)
            verify_manifest(root)
            self.assertEqual((root / 'manifest.json').stat().st_nlink, 1)


if __name__ == '__main__':
    unittest.main()
