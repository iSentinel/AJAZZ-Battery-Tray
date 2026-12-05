"""Exercise Windows session ZIP layout and fail-closed importer boundaries."""

from contextlib import redirect_stdout, redirect_stderr
from io import StringIO
import json
import os
from pathlib import Path
import stat
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from compare_diagnostic_timeline import main, timeline
from read_diagnostic_session import load_session, MAX_ARCHIVE, MAX_REPORT, MAX_REPORTS, MAX_TOTAL, read_archive, unique_object
from run_offline_qa import MAX_EVIDENCE, read_evidence
from test_compare_diagnostic_timeline import field_report


def fixture() -> tuple[dict, dict]:
    """Mirror the exporter with synthetic full reports and owner markers."""
    texts = {f'snapshot-{i:02d}.txt': field_report(93, f'07:0{i + 2}:42')
             for i in (1, 2)}
    entries = [{'file': name, 'marker': marker,
                'addedUtc': f'2026-11-25T07:0{i + 2}:43.1234567+00:00',
                'bytes': len(text.encode('utf-8'))}
               for i, ((name, text), marker) in enumerate(
                   zip(texts.items(), ('Baseline', 'BluetoothSelected')), 1)]
    manifest = {'schema': 'diagnostic-session-v1', 'identityBinding': 'NOT_VERIFIED',
                'markers': 'OWNER_ANNOTATED', 'entries': entries}
    return texts, manifest


def write_zip(path: Path, texts: dict, manifest: dict | str) -> None:
    """Write a local fixture, not a hardware report."""
    with zipfile.ZipFile(path, 'w', compression=zipfile.ZIP_DEFLATED) as archive:
        for name, data in texts.items():
            archive.writestr(name, data)
        archive.writestr('manifest.json', manifest if isinstance(manifest, str)
                         else json.dumps(manifest))


def budget_fixture(sizes: list[int]) -> tuple[dict, dict]:
    """Produce synthetic byte-budget fixtures independent of native hardware."""
    texts = {f'snapshot-{i:02d}.txt': 'x' * size
             for i, size in enumerate(sizes, 1)}
    entries = [{'file': name, 'marker': 'Other', 'bytes': len(text),
                'addedUtc': f'2026-11-25T07:00:{i:02d}Z'}
               for i, (name, text) in enumerate(texts.items(), 1)]
    return texts, {'schema': 'diagnostic-session-v1', 'identityBinding': 'NOT_VERIFIED',
                   'markers': 'OWNER_ANNOTATED', 'entries': entries}


class SessionImportTests(unittest.TestCase):
    """Test strict manifest, names, times, sizes and no extraction."""

    def test_valid_archive_cli_and_owner_annotations(self) -> None:
        """Preserve owner marker provenance without claiming transport state."""
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / 'test.zip'
            write_zip(path, *fixture())
            out = StringIO()
            with redirect_stdout(out):
                self.assertEqual(main(['--session', str(path)]), 0)
            result = json.loads(out.getvalue())
            self.assertEqual(result['snapshots'][1]['owner_annotation']['marker'],
                             'BluetoothSelected')
            self.assertEqual(result['identity_binding'], 'NOT_VERIFIED')
            self.assertEqual(result['snapshots'][1]['usb']['state'], 'unavailable')
            self.assertEqual(list(Path(root).iterdir()), [path])
            self.assertNotIn('RX buffer', out.getvalue())

    def test_initial_passive_snapshot_without_aula_poll(self) -> None:
        """Handle the actual unchecked AULA emitter state without assuming absence."""
        texts, _ = fixture()
        first, second = texts.values()
        first = first.replace('interval=30s; UTC: 2026-11-25T06:34:42.4935390+00:00',
                              'interval=30s; UTC: never')
        start = first.index('[AULA L99 last measurement]')
        first = first[:start] + first[start:].replace(
            'Receiver present: True; presence known: True',
            'Receiver present: unknown; presence known: unknown', 1)
        first = first.replace('Battery: 62; status: Fresh 2.4 GHz battery reply',
                              'Battery: unavailable; status: not checked')
        first = first.replace('Last successful battery: 62; UTC: 2026-11-25T06:34:42.4935390+00:00',
                              'Last successful battery: unavailable; UTC: never')
        row = timeline([first, second])['snapshots'][0]['aula']
        self.assertEqual(row['state'], 'not_checked')
        self.assertIsNone(row['receiver_present'])
        self.assertIsNone(row['fresh_percent'])
        with self.assertRaises(ValueError):
            timeline([first.replace('Display cache active: False',
                                    'Display cache active: True'), second])

    def test_roundtrip_contract_wired_to_native_exporter(self) -> None:
        """Keep Windows CI running the production exporter and Python verifier."""
        root = Path(__file__).resolve().parents[1]
        workflow = (root / '.github/workflows/build.yml').read_text()
        fixture_code = (root / 'tests/AjazzBatteryTray.Tests/DiagnosticSessionInterop.cs').read_text()
        self.assertIn('--export-diagnostic-session-fixture', workflow)
        self.assertIn('python tools/verify_diagnostic_session_roundtrip.py $archive', workflow)
        self.assertIn('session.Export(output)', fixture_code)
        self.assertIn('FileMode.CreateNew', fixture_code)

    def test_extra_traversal_or_missing_member(self) -> None:
        """Reject any name outside the exact ordered set."""
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / 'test.zip'
            for name in ('../escape.txt', 'snapshot-03.txt', '/absolute.txt'):
                texts, manifest = fixture()
                texts[name] = 'unexpected'
                write_zip(path, texts, manifest)
                with self.assertRaises(ValueError):
                    load_session(path)

    def test_manifest_mismatch(self) -> None:
        """Reject unexpected provenance, byte counts, markers and timestamps."""
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / 'test.zip'
            for field, value in [('marker', 'invented'), ('bytes', 1),
                                 ('bytes', True), ('addedUtc', 'never'),
                                 ('file', '../escape.txt')]:
                texts, manifest = fixture()
                manifest['entries'][1][field] = value
                write_zip(path, texts, manifest)
                with self.assertRaises(ValueError):
                    load_session(path)
            texts, manifest = fixture()
            manifest['identityBinding'] = 'VERIFIED'
            write_zip(path, texts, manifest)
            with self.assertRaises(ValueError):
                load_session(path)

    def test_duplicate_json_and_member(self) -> None:
        """Reject duplicate keys and duplicate archive names."""
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / 'test.zip'
            texts, manifest = fixture()
            write_zip(path, texts, json.dumps(manifest)[:-1] + ', "schema":"diagnostic-session-v1"}')
            with self.assertRaises(ValueError):
                load_session(path)
            write_zip(path, texts, manifest)
            with zipfile.ZipFile(path, 'a') as archive, self.assertWarns(UserWarning):
                archive.writestr('snapshot-01.txt', 'duplicate')
            with self.assertRaises(ValueError):
                load_session(path)

    def test_oversize_and_symlink_member(self) -> None:
        """Reject oversized compressed content and archive symlink types."""
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / 'test.zip'
            texts, manifest = fixture()
            texts['snapshot-01.txt'] = 'x' * (MAX_REPORT + 1)
            write_zip(path, texts, manifest)
            with self.assertRaises(ValueError):
                load_session(path)
            texts, manifest = fixture()
            with zipfile.ZipFile(path, 'w') as archive:
                link = zipfile.ZipInfo('snapshot-01.txt')
                link.create_system = 3
                link.external_attr = (stat.S_IFLNK | 0o777) << 16
                archive.writestr(link, texts['snapshot-01.txt'])
                archive.writestr('snapshot-02.txt', texts['snapshot-02.txt'])
                archive.writestr('manifest.json', json.dumps(manifest))
            with self.assertRaises(ValueError):
                load_session(path)

    def test_importer_count_and_aggregate_boundaries(self) -> None:
        """Accept exact native budgets and reject one extra byte or report."""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'test.zip'
            for sizes in ([1] * MAX_REPORTS, [MAX_REPORT] * (MAX_TOTAL // MAX_REPORT)):
                texts, manifest = budget_fixture(sizes)
                write_zip(path, texts, manifest)
                entries = load_session(path)
                self.assertEqual(len(entries), len(sizes))
                self.assertEqual(sum(len(t) for t, _ in entries), sum(sizes))
            for sizes, reason in (([1] * (MAX_REPORTS + 1), 'member count'),
                                  ([MAX_REPORT] * (MAX_TOTAL // MAX_REPORT) + [1], 'session size'),
                                  ([MAX_REPORT + 1, 1], 'invalid archive member')):
                write_zip(path, *budget_fixture(sizes))
                with self.assertRaisesRegex(ValueError, reason):
                    load_session(path)

    def test_archive_identity_and_separate_budget(self) -> None:
        """Preserve the archive limit without widening the QA evidence ceiling."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / 'test.zip'
            write_zip(path, *fixture())
            self.assertEqual(len(load_session(path)), 2)
            alias = root / 'alias.zip'
            os.link(path, alias)
            for linked in (path, alias):
                with self.assertRaises(ValueError):
                    load_session(linked)
            alias.unlink()
            with self.assertRaises(ValueError):
                read_archive(root)
            path.write_bytes(b'x' * MAX_ARCHIVE)
            self.assertEqual(len(read_archive(path)), MAX_ARCHIVE)
            with self.assertRaises(ValueError):
                read_evidence(path, MAX_ARCHIVE)
            with self.assertRaises(ValueError):
                read_evidence(path, MAX_EVIDENCE)
            with path.open('ab') as stream:
                stream.write(b'x')
            with self.assertRaises(ValueError):
                read_archive(path)
            try:
                alias.symlink_to(path)
            except (OSError, NotImplementedError):
                return
            with self.assertRaises(ValueError):
                read_archive(alias)

    def test_archive_path_replaced_after_read(self) -> None:
        """Reject a same-size replacement between read and final path check."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / 'test.zip'
            path.write_bytes(b'first')
            replacement = root / 'replacement.zip'
            replacement.write_bytes(b'other')
            original = Path.lstat
            calls = 0

            def observed(target: Path) -> os.stat_result:
                """Replace the file only at its final identity check."""
                nonlocal calls
                if target == path:
                    calls += 1
                    if calls == 2:
                        path.rename(root / 'previous.zip')
                        replacement.rename(path)
                return original(target)

            with patch.object(Path, 'lstat', observed), self.assertRaisesRegex(
                    ValueError, 'Evidence changed during read'):
                read_archive(path)
            self.assertEqual(calls, 2)

    def test_legacy_duplicate_hook_contract(self) -> None:
        """Retain the existing public hook for other evidence CLI consumers."""
        self.assertEqual(json.loads('{"key":1}', object_pairs_hook=unique_object), {'key': 1})
        with self.assertRaisesRegex(ValueError, 'duplicate manifest key'):
            json.loads('{"key":1,"key":2}', object_pairs_hook=unique_object)

    def test_manifest_strict_json(self) -> None:
        """Reject deep nesting, decoded duplicate keys and nonstandard constants."""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'test.zip'
            texts, manifest = fixture()
            valid = json.dumps(manifest)
            invalid = ((valid[:-1] + ', "schem\\u0061":"diagnostic-session-v1"}', 'Duplicate'),
                       (valid[:-1] + ', "extra":' + '[' * 80 + '0' + ']' * 80 + '}', 'nesting'),
                       (valid.replace('"OWNER_ANNOTATED"', 'NaN'), 'Nonstandard'),
                       (valid + ' ' * 65536, 'invalid archive member'))
            for raw, reason in invalid:
                write_zip(path, texts, raw)
                with self.assertRaisesRegex(ValueError, reason):
                    load_session(path)

    def test_native_annotation_tick_order(self) -> None:
        """Accept consecutive .NET ticks without changing normalized JSON."""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'test.zip'
            texts, manifest = fixture()
            first = '2026-11-25T07:05:43.1234561+00:00'
            second = '2026-11-25T07:05:43.1234562+00:00'
            manifest['entries'][0]['addedUtc'] = first
            manifest['entries'][1]['addedUtc'] = second
            write_zip(path, texts, manifest)
            entries = load_session(path)
            normalized = '2026-11-25T07:05:43.123456+00:00'
            self.assertEqual([a['added_utc'] for _, a in entries], [normalized, normalized])
            result = timeline([t for t, _ in entries], [a for _, a in entries])
            self.assertEqual(len(result['transitions']), 1)
            self.assertEqual(result['snapshots'][1]['owner_annotation'],
                             {'marker': 'BluetoothSelected', 'added_utc': normalized})
            for invalid in (first, '2026-11-25T07:05:43.1234560Z',
                            '2026-11-25T07:05:43.1234561Z'):
                manifest['entries'][1]['addedUtc'] = invalid
                write_zip(path, texts, manifest)
                with self.assertRaisesRegex(ValueError, 'invalid annotation chronology'):
                    load_session(path)

    def test_annotation_precision_and_utc_boundaries(self) -> None:
        """Reject malformed ticks and equivalent instants; accept second rollover."""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'test.zip'
            texts, manifest = fixture()
            first, second = manifest['entries']
            first['addedUtc'] = '2026-11-25T07:05:43.9999999Z'
            second['addedUtc'] = '2026-11-25T07:05:44+00:00'
            write_zip(path, texts, manifest)
            self.assertEqual(len(load_session(path)), 2)
            first['addedUtc'] = '2026-11-25T07:05:43.1Z'
            for invalid in ('2026-11-25T07:05:43.1000000+00:00',
                            '2026-11-25T07:05:44.12345678Z',
                            '2026-11-25T07:05:44.123456\u0661Z',
                            '2026-11-25T07:05:44+01:00', 'never',
                            '2026-02-30T07:05:44Z'):
                second['addedUtc'] = invalid
                write_zip(path, texts, manifest)
                with self.assertRaises(ValueError):
                    load_session(path)

    def test_native_annotation_capture_chronology_cli(self) -> None:
        """Use original ticks for ZIP CLI validation and redact them on output."""
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'test.zip'
            texts, manifest = fixture()
            texts['snapshot-01.txt'] = field_report(93, '07:03:42.1234567')
            first = manifest['entries'][0]
            first['bytes'] = len(texts['snapshot-01.txt'].encode('utf-8'))
            for tick, expected in ((6, 2), (7, 0), (8, 0)):
                first['addedUtc'] = f'2026-11-25T07:03:42.123456{tick}Z'
                write_zip(path, texts, manifest)
                legacy = load_session(path)[0][1]
                exact = load_session(path, native=True)[0][1]
                self.assertEqual(legacy['added_utc'], '2026-11-25T07:03:42.123456+00:00')
                self.assertEqual(exact['added_utc'], first['addedUtc'])
                out, err = StringIO(), StringIO()
                with redirect_stdout(out), redirect_stderr(err):
                    self.assertEqual(main(['--session', str(path)]), expected)
                if expected == 2:
                    self.assertEqual(out.getvalue(), '')
                    self.assertNotIn(str(path), err.getvalue())
                else:
                    result = json.loads(out.getvalue())
                    self.assertEqual(result['snapshots'][0]['owner_annotation'], legacy)

    def test_invalid_annotation_time_and_corrupt_zip(self) -> None:
        """Fail without partial JSON or echoing untrusted filenames."""
        texts, manifest = fixture()
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / 'test.zip'
            manifest['entries'][0]['addedUtc'] = '2026-11-25T07:00:00+00:00'
            write_zip(path, texts, manifest)
            entries = load_session(path)
            with self.assertRaises(ValueError):
                timeline([t for t, _ in entries], [a for _, a in entries])
            path.write_bytes(b'not a zip')
            out, err = StringIO(), StringIO()
            with redirect_stdout(out), redirect_stderr(err):
                self.assertEqual(main(['--session', str(path)]), 2)
            self.assertEqual(out.getvalue(), '')
            self.assertNotIn(str(path), err.getvalue())


if __name__ == '__main__':
    unittest.main()
