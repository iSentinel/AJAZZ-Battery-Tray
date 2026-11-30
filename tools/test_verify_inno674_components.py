"""Regression tests for proposed compiler input identity."""

import hashlib
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from compare_inno_compiler import NAMES
from verify_inno674_components import VENDOR, main, verify


class Inno674ComponentTests(unittest.TestCase):
    """Require exact hashes, paths and all reviewed names."""

    def test_pin_file_refusal(self) -> None:
        """Reject linked and ambiguous pin documents before compiler inspection."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path, alias, out = root / 'pins.json', root / 'alias.json', root / 'report.json'
            args = ['--root', directory, '--output', str(out)]
            path.write_bytes(b'{}')
            os.link(path, alias)
            with patch('verify_inno674_components.PIN', alias), patch(
                    'verify_inno674_components.verify') as verify_inputs:
                self.assertEqual(main(args), 2)
                verify_inputs.assert_not_called()
            alias.unlink()
            for raw in (b'{"schema":1,"schema":2}', b'{"value":NaN}', b'[' * 70 + b']' * 70):
                path.write_bytes(raw)
                with patch('verify_inno674_components.PIN', path), patch(
                        'verify_inno674_components.verify') as verify_inputs:
                    self.assertEqual(main(args), 2)
                    verify_inputs.assert_not_called()
            self.assertFalse(out.exists())

    def test_exact_and_changed(self) -> None:
        """All synthetic input files must match their reviewed pins."""
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            rows = []
            for name in sorted(NAMES):
                data = name.encode()
                (root / name).write_bytes(data)
                rows.append({'name': name, 'bytes': len(data),
                             'sha256': hashlib.sha256(data).hexdigest()})
            pins = {'schema': 'inno-674-component-pins-v1', 'engine_version': '6.7.4',
                    'vendor_sha256': VENDOR, 'files': rows}
            self.assertEqual(len(verify(root, pins)['files']), 38)
            with self.assertRaises(ValueError):
                verify(root, dict(pins, files=rows[:-1]))
            (root / rows[0]['name']).write_bytes(b'other')
            with self.assertRaises(ValueError):
                verify(root, pins)


if __name__ == '__main__':
    unittest.main()
