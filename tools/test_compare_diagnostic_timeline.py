"""Synthetic timeline regressions based on the observed field layout."""

import json
import unittest

from compare_diagnostic_timeline import gate_sequences, timeline, timestamp_relation, sample_relations
from compare_ready_clear import parse_matrix
from test_beta60_field_report_import import projected_report
from test_compare_ready_clear import report
from normalize_device_diagnostics import MATRIX


def field_report(field: int, time: str) -> str:
    """Join redacted extended projection and synthetic six-probe matrix."""
    prefix = projected_report().split(MATRIX)[0]
    prefix = prefix.replace('2026-11-25T06:34:49.3697656', f'2026-11-25T{time}')
    matrix = report(field).split(MATRIX, 1)[1]
    matrix = matrix.replace('2026-11-24T21:22:33', f'2026-11-25T{time}')
    return prefix + MATRIX + matrix


class DiagnosticTimelineTests(unittest.TestCase):
    """Never equate repeated raw observations with a validated battery."""

    def test_gate_sequences_scoped(self) -> None:
        """Keep transitions within one observed collection and completed exchange."""
        def pair(gate: str) -> str:
            """Build a synthetic successful Apple GET and its classification."""
            return ('05.get.result=0x00000000 length=65\n'
                    '05.reply.first_bytes=omitted\nF7 policy gate: ' + gate)
        text = '\n'.join(('STEP: collection.open', pair('ReadUnavailable'),
                          pair('Accepted'), 'STEP: collection.open',
                          pair('Offline'), '05.get.result=0x00000001 length=0',
                          pair('Accepted')))
        result = gate_sequences(text, True)
        self.assertEqual(result['reported_gate_counts'],
                         {'Accepted': 2, 'Offline': 1, 'ReadUnavailable': 1})
        self.assertEqual(result['reported_transitions'],
                         [{'from': 'ReadUnavailable', 'to': 'Accepted', 'count': 1}])
        self.assertNotIn('omitted', json.dumps(result))

    def test_gate_sequences_reject_orphan_and_duplicate(self) -> None:
        """Do not accept labels outside a successful in-scope transfer."""
        get = 'Interface: synthetic\nSET F7 / GET 05 (65 bytes): OK; header=omitted'
        for text in ('F7 policy gate: Accepted', get + '\nF7 policy gate: invented',
                     get + '\nunrelated section\nF7 policy gate: Accepted',
                     get + '\nF7 policy gate: Accepted\nF7 policy gate: Offline'):
            with self.subTest(text=text), self.assertRaises(ValueError):
                gate_sequences(text, False)

    def test_gate_sequence_missing_label_breaks_transition(self) -> None:
        """Missing classifications never bridge two observations."""
        get = 'SET F7 / GET 05 (65 bytes): OK; header=omitted'
        text = '\n'.join(('Interface: synthetic', get, 'F7 policy gate: Offline',
                          get, get, 'F7 policy gate: Accepted'))
        result = gate_sequences(text, False)
        self.assertEqual(result['reported_transitions'], [])
        self.assertEqual(sum(result['reported_gate_counts'].values()), 2)

    def test_timestamp_relation_boundaries(self) -> None:
        """Never use snapshot time as a substitute for a missing sample timestamp."""
        a, b, c = ('2026-01-01T00:00:00+00:00', '2026-01-01T00:01:00+00:00',
                   '2026-01-01T00:02:00+00:00')
        for first, second, expected in (
                (a, a, 'SAME_REPORTED_TIMESTAMP'), (a, b, 'LATER_REPORTED_TIMESTAMP'),
                (b, a, 'EARLIER_REPORTED_TIMESTAMP'), (None, b, 'MISSING_TIMESTAMP'),
                (c, b, 'FUTURE_TIMESTAMP')):
            with self.subTest(expected=expected):
                self.assertEqual(timestamp_relation(first, second, b, c), expected)

    def test_sample_relations_edition_scope(self) -> None:
        """Never compare different edition clocks as one device observation."""
        first = {'edition': 'windows'}
        second = {'edition': 'universal'}
        self.assertEqual(set(sample_relations(first, second).values()), {'DIFFERENT_EDITION'})
        apple = {'edition': 'universal', 'snapshot_utc': '2026-01-01T00:01:00Z',
                 'usb': {'last_verified_utc': '2026-01-01T00:00:00Z'}, 'aula': None}
        later = dict(apple, snapshot_utc='2026-01-01T00:02:00Z')
        self.assertEqual(sample_relations(apple, later), {
            'usb': 'SAME_REPORTED_TIMESTAMP', 'aula_poll': 'MISSING_TIMESTAMP',
            'aula_last_good': 'MISSING_TIMESTAMP'})

    def test_order_and_unchanged_unverified(self) -> None:
        """Sort by actual capture time and keep the F7 value unverified."""
        first = field_report(93, '07:03:42')
        second = field_report(93, '07:04:42')
        result = timeline([second, first])
        self.assertEqual(result['transitions'][0]['unverified_field_change'], 'UNCHANGED')
        self.assertIsNone(result['snapshots'][0]['usb']['percent'])
        self.assertEqual(result['snapshots'][0]['ready_clear_unverified']['matrix_field'], 93)
        self.assertNotIn('RX buffer', json.dumps(result))
        self.assertEqual(result['identity_binding'], 'NOT_VERIFIED')

    def test_native_capture_tick_order(self) -> None:
        """Sort adjacent .NET ticks even when normalized JSON times coincide."""
        first = field_report(93, '07:05:43.1234561')
        second = field_report(94, '07:05:43.1234562')
        result = timeline([second, first])
        rows = result['snapshots']
        self.assertEqual([r['ready_clear_unverified']['matrix_field'] for r in rows], [93, 94])
        self.assertEqual(rows[0]['snapshot_utc'], rows[1]['snapshot_utc'])
        self.assertEqual(result['transitions'][0]['unverified_field_change'], 'CHANGED')
        with self.assertRaisesRegex(ValueError, 'duplicate capture timestamp'):
            timeline([first, first.replace('1234561+00:00', '1234561Z')])

    def test_cache_and_fresh_separate(self) -> None:
        """Preserve last-good AULA while explicitly marking a missing reply."""
        first = field_report(93, '07:03:42')
        second = field_report(93, '07:04:42').replace(
            'Battery: 62; status: Fresh 2.4 GHz battery reply',
            'Battery: unavailable; status: Receiver present; keyboard asleep or no valid reply')
        second = second.replace('Consecutive no-reply polls: 0', 'Consecutive no-reply polls: 5')
        second = second.replace('Display cache active: False', 'Display cache active: True')
        second = second.replace('interval=30s; UTC: 2026-11-25T06:34:42.4935390',
                                'interval=30s; UTC: 2026-11-25T07:04:23')
        result = timeline([first, second])
        self.assertEqual(result['transitions'][0]['aula_state_before'], 'fresh')
        self.assertEqual(result['transitions'][0]['aula_state_after'], 'cached')
        rows = result['snapshots']
        self.assertEqual(rows[0]['aula']['state'], 'fresh')
        self.assertEqual(rows[1]['aula']['state'], 'cached')
        self.assertIsNone(rows[1]['aula']['fresh_percent'])
        self.assertEqual(rows[1]['aula']['last_good_percent'], 62)
        self.assertEqual(result['transitions'][0]['reported_sample_timestamp_relations'], {
            'usb': 'MISSING_TIMESTAMP', 'aula_poll': 'LATER_REPORTED_TIMESTAMP',
            'aula_last_good': 'SAME_REPORTED_TIMESTAMP'})

    def test_ordinary_sample_timestamp_reuse(self) -> None:
        """Later reports may repeat a timestamp without a new ordinary reading."""
        first = field_report(93, '07:03:42')
        second = field_report(93, '07:04:42')
        sample = 'USB sample UTC: 2026-11-25T07:03:00Z; scheduled: False'
        def add_stamp(text: str, line: str) -> str:
            """Insert the provenance immediately after the ordinary battery field."""
            lines = text.splitlines()
            index = next(i for i, value in enumerate(lines) if value.startswith('Battery: '))
            lines.insert(index + 1, line)
            return '\n'.join(lines)
        first = add_stamp(first, sample)
        second = add_stamp(second, sample.replace('False', 'True'))
        result = timeline([second, first])
        self.assertEqual(result['transitions'][0]['reported_sample_timestamp_relations']['usb'],
                         'SAME_REPORTED_TIMESTAMP')
        self.assertIsNone(result['snapshots'][1]['usb']['reported_age_eligible_percent'])
        self.assertEqual(result['identity_binding'], 'NOT_VERIFIED')

    def test_usb_native_sample_relations(self) -> None:
        """Use original USB ticks, not the batch timestamp or normalized string."""
        def sampled(capture: str, stamp: str, scheduled: bool = False) -> str:
            """Insert one typed provenance field in the ordinary-poll scope."""
            text = field_report(93, capture)
            return text.replace('unverified mouse field (not telemetry)=93\n[AULA',
                                f'USB sample UTC: {stamp}; scheduled: {scheduled}\n'
                                'unverified mouse field (not telemetry)=93\n[AULA', 1)

        first = sampled('07:03:42.1234567', '2026-11-25T07:03:00.1234561Z')
        for stamp, expected in (
            ('2026-11-25T07:03:00.1234562Z', 'LATER_REPORTED_TIMESTAMP'),
            ('2026-11-25T07:03:00.1234560Z', 'EARLIER_REPORTED_TIMESTAMP'),
            ('2026-11-25T07:03:00.1234561+00:00', 'SAME_REPORTED_TIMESTAMP'),
            ('2026-11-25T07:04:42.1234568Z', 'FUTURE_TIMESTAMP'),
            ('never', 'MISSING_TIMESTAMP'),
        ):
            with self.subTest(stamp=stamp):
                second = sampled('07:04:42.1234567', stamp, True)
                result = timeline([second, first])
                relation = result['transitions'][0]['reported_sample_timestamp_relations']['usb']
                self.assertEqual(relation, expected)
                self.assertIsNone(result['snapshots'][1]['usb']['reported_age_eligible_percent'])
        result = timeline([first, field_report(93, '07:04:42')])
        self.assertEqual(result['transitions'][0]['reported_sample_timestamp_relations']['usb'],
                         'MISSING_TIMESTAMP')

    def test_duplicate_and_missing_matrix(self) -> None:
        """Do not invent a change when evidence is incomplete."""
        first = field_report(93, '07:03:42')
        with self.assertRaises(ValueError):
            timeline([first, first])
        second = field_report(93, '07:04:42')
        lines = second.splitlines()
        lines.pop(next(i for i, line in enumerate(lines) if line.startswith('RX buffer')))
        self.assertIsNone(parse_matrix('\n'.join(lines))[1])
        self.assertEqual(timeline([first, '\n'.join(lines)])['transitions'][0]
                         ['unverified_field_change'], 'NOT_COMPARABLE')

    def test_absent_receiver_then_return(self) -> None:
        """Confirmed absence is not a zero battery or a comparable field."""
        first = field_report(93, '07:03:42')
        absent = field_report(93, '07:04:42').split(MATRIX)[0] + MATRIX
        absent += '\nMatching MI_02 paths: 0'
        absent = absent.replace('receiver count=1', 'receiver count=0')
        absent = absent.replace('Receiver present: True; presence known: True',
                                'Receiver present: False; presence known: True', 1)
        last = field_report(93, '07:05:42')
        result = timeline([first, absent, last])
        self.assertEqual(result['snapshots'][1]['active_capture']['outcome'], 'receiver_absent')
        self.assertEqual(result['transitions'][1]['usb_state_before'], 'absent')
        self.assertEqual(result['transitions'][1]['usb_state_after'], 'unavailable')
        self.assertEqual(result['transitions'][1]['unverified_field_change'], 'NOT_COMPARABLE')

    def test_aula_native_tick_relations(self) -> None:
        """Distinguish adjacent sample ticks and reject future observations."""
        first = field_report(93, '07:03:42.1234567')
        second = field_report(93, '07:04:42.1234567')
        changed = second.replace('06:34:42.4935390', '06:34:42.4935391')
        result = timeline([changed, first])
        self.assertEqual(result['transitions'][0]['reported_sample_timestamp_relations'], {
            'usb': 'MISSING_TIMESTAMP', 'aula_poll': 'LATER_REPORTED_TIMESTAMP',
            'aula_last_good': 'LATER_REPORTED_TIMESTAMP'})
        self.assertEqual(result['snapshots'][0]['aula']['last_read_utc'],
                         result['snapshots'][1]['aula']['last_read_utc'])
        for invalid in (first.replace('06:34:42.4935390', '07:03:42.1234568'),
                        first.replace('06:34:42.4935390', '06:34:42.4935391', 1)):
            with self.assertRaises(ValueError):
                timeline([invalid, second])

    def test_aula_native_cache_expiry_boundary(self) -> None:
        """Keep one tick before expiry but reject exact or later expiry."""
        first = field_report(93, '07:03:42')
        base = field_report(93, '07:04:42').replace(
            'Battery: 62; status: Fresh 2.4 GHz battery reply',
            'Battery: unavailable; status: Receiver present; keyboard asleep or no valid reply')
        base = base.replace('Consecutive no-reply polls: 0', 'Consecutive no-reply polls: 1')
        base = base.replace('Display cache active: False', 'Display cache active: True')
        base = base.replace('interval=30s; UTC: 2026-11-25T06:34:42.4935390',
                            'interval=30s; UTC: 2026-11-25T07:04:00.1234567')
        for tick, valid in ((8, True), (7, False), (6, False)):
            text = base.replace('2026-11-25T06:34:42.4935390',
                                f'2026-11-24T07:04:00.123456{tick}')
            if valid:
                self.assertEqual(timeline([first, text])['snapshots'][1]['aula']['state'], 'cached')
            else:
                with self.assertRaisesRegex(ValueError, 'inconsistent AULA cache'):
                    timeline([first, text])

    def test_inconsistent_aula_rejected(self) -> None:
        """A cache cannot be fresh or come from a future observation."""
        first = field_report(93, '07:03:42')
        second = field_report(93, '07:04:42')
        with self.assertRaises(ValueError):
            timeline([first, second.replace('Display cache active: False',
                                           'Display cache active: True')])
        with self.assertRaises(ValueError):
            timeline([first, second.replace('06:34:42.4935390', '08:34:42.4935390')])


if __name__ == '__main__':
    unittest.main()
