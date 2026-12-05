"""Qualify local advisory CLI outcomes without external service requests."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from build_product_notice_sbom import encode
from inventory_dotnet_pack_licenses import PACKS
from test_audit_product_sbom_advisories import fixture
from test_crosscheck_product_sbom_osv import query

TOOLS = Path(__file__).resolve().parent


class AdvisoryCliContracts(unittest.TestCase):
    """Check subprocess outcomes, retained observations and refusal paths."""

    def setUp(self) -> None:
        """Write synthetic local evidence for the four reviewed package IDs."""
        temp = tempfile.TemporaryDirectory(prefix='PRIVATE_CANARY-')
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        bom, binding, schema = fixture()
        self.bom = self.write('bom.json', bom)
        self.binding = self.write('binding.json', binding)
        self.schema = self.write('schema.json', schema)
        self.query = self.write('query.json', query())
        self.write('index.json', [
            {'@name': name, '@id': 'https://api.nuget.org/v3-vulnerabilities/'
             f'2026.01.01/vulnerability.{name}.json', '@updated': '2026-01-01T00:00:00Z'}
            for name in ('base', 'update')])
        self.write('base.json', {'synthetic.unrelated': []})
        self.write('update.json', {})

    def write(self, name: str, value: object) -> Path:
        """Preserve the synthetic BOM's original deterministic encoding."""
        path = self.root / name
        path.write_bytes(encode(value))
        return path

    def invoke(self, command: str, args: list[str], output: Path, code: int,
               marker: str) -> None:
        """Require bounded noninteractive process behavior and redacted errors."""
        result = subprocess.run(
            [sys.executable, str(TOOLS / (command + '.py')), *args,
             '--output', str(output)], stdin=subprocess.DEVNULL,
            capture_output=True, text=True, encoding='utf-8', timeout=20, check=False)
        combined = result.stdout + result.stderr
        self.assertEqual(result.returncode, code, combined)
        self.assertIn(marker, combined)
        self.assertNotIn('Traceback', combined)
        self.assertNotIn('PRIVATE_CANARY', combined)

    def observation(self, output: Path, auth_key: str) -> dict:
        """Never infer authenticity, freshness or admission from fixture results."""
        data = json.loads(output.read_bytes())
        for key in (auth_key, 'freshness_gate', 'release_admission'):
            self.assertEqual(data[key], 'NOT_VERIFIED')
        return data

    def nuget_match(self) -> None:
        """Place one synthetic matching advisory in the update partition."""
        name, version, _ = PACKS['core']
        self.write('update.json', {name.lower(): [
            {'url': 'https://github.com/advisories/GHSA-aaaa-bbbb-cccc',
             'severity': 2, 'versions': f'[{version}]'}]})

    def test_nuget_process(self) -> None:
        """Distinguish empty matches, positive evidence and incomplete input."""
        command = 'audit_pinned_nuget_advisories'
        args = ['--snapshot', str(self.root)]
        clear, matched, invalid = [self.root / (n + '.json')
                                   for n in ('clear', 'matched', 'invalid')]
        self.invoke(command, args, clear, 0, 'PASS: no matching ranges')
        data = self.observation(clear, 'snapshot_authentication')
        self.assertEqual(len(data['packages']), 4)
        self.assertFalse(any(p['matches'] for p in data['packages']))
        self.nuget_match()
        self.invoke(command, args, matched, 2, 'FAIL: matching advisory ranges')
        data = self.observation(matched, 'snapshot_authentication')
        self.assertEqual(sum(len(p['matches']) for p in data['packages']), 1)
        previous = clear.read_bytes()
        self.invoke(command, args, clear, 2, 'ERROR:')
        self.assertEqual(clear.read_bytes(), previous)
        (self.root / 'update.json').unlink()
        self.invoke(command, args, invalid, 2, 'ERROR:')
        self.assertFalse(invalid.exists())

    def test_product_advisory_process(self) -> None:
        """Bind observations to a synthetic BOM and reject changed bindings."""
        command = 'audit_product_sbom_advisories'
        args = ['--sbom', str(self.bom), '--binding', str(self.binding),
                '--schema-evidence', str(self.schema), '--snapshot', str(self.root)]
        clear, matched, invalid = [self.root / (n + '.json')
                                   for n in ('clear', 'matched', 'invalid')]
        self.invoke(command, args, clear, 0, 'NO_MATCHING_RANGES')
        self.assertEqual(self.observation(clear, 'snapshot_authentication')['result'],
                         'NO_MATCHING_RANGES')
        self.nuget_match()
        self.invoke(command, args, matched, 2, 'MATCHES_FOUND')
        data = self.observation(matched, 'snapshot_authentication')
        self.assertEqual(data['result'], 'MATCHES_FOUND')
        self.assertEqual(data['other_components'], 'NOT_VERIFIED')
        previous = clear.read_bytes()
        self.invoke(command, args, clear, 2, 'FAIL:')
        self.assertEqual(clear.read_bytes(), previous)
        self.write('schema.json', {'schema': 'invalid'})
        self.invoke(command, args, invalid, 2, 'FAIL:')
        self.assertFalse(invalid.exists())

    def test_osv_process(self) -> None:
        """Reject incomplete responses and retain observed positive identifiers."""
        command = 'crosscheck_product_sbom_osv'
        response = self.write('response.json', {'results': [{}, {}, {}, {}]})
        args = ['--sbom', str(self.bom), '--binding', str(self.binding),
                '--query', str(self.query), '--response', str(response)]
        clear, matched, invalid = [self.root / (n + '.json')
                                   for n in ('clear', 'matched', 'invalid')]
        self.invoke(command, args, clear, 0, 'NO_IDS_RETURNED')
        self.assertEqual(self.observation(clear, 'response_authentication')['result'],
                         'NO_IDS_RETURNED')
        self.write('response.json', {'results': [{'vulns': [{'id': 'GHSA-aaaa-bbbb-cccc'}]},
                                                 {}, {}, {}]})
        self.invoke(command, args, matched, 2, 'MATCHES_FOUND')
        data = self.observation(matched, 'response_authentication')
        self.assertEqual(data['packages'][0]['ids'], ['GHSA-aaaa-bbbb-cccc'])
        previous = clear.read_bytes()
        self.invoke(command, args, clear, 2, 'FAIL:')
        self.assertEqual(clear.read_bytes(), previous)
        self.write('response.json', {'results': [{}, {}, {}, {'next_page_token': 'next'}]})
        self.invoke(command, args, invalid, 2, 'FAIL:')
        self.assertFalse(invalid.exists())


if __name__ == '__main__':
    unittest.main()
