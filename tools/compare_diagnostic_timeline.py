#!/usr/bin/env python3
"""Compare local diagnostic snapshots without merging device identities."""

import argparse
from datetime import datetime
from decimal import Decimal
import json
import re
from collections import Counter
from pathlib import Path
import sys
import zipfile
import zlib

from analyze_apple_diagnostics import field
from analyze_aula_sleep import clipboard_fields, extended_summary, parse_summary
from compare_apex_reports import read_report
from compare_ready_clear import disagreement, parse_matrix
from normalize_device_diagnostics import FULL, MATRIX, ORDINARY, TRACE, WINDOWS, elapsed_ticks, native_utc, normalize, windows_sample_provenance
from read_diagnostic_session import load_session

MAX_REPORTS = 32


def aula_native_times(text: str) -> tuple[str | None, str | None, Decimal]:
    """Read the exact UTC fields from the validated AULA section projection."""
    fields, cache = clipboard_fields(extended_summary(text).splitlines())
    read, good = fields['Last read UTC'], cache['time']
    return (None if read == 'never' else read, None if good == 'never' else good,
            Decimal(cache['lifetime']))


def aula_observation(text: str, stamp: tuple[datetime, int]) -> dict | None:
    """Separate last successful reading from a current verified reply."""
    if '[AULA L99 last measurement]' not in text.splitlines():
        return None
    sample = parse_summary(text)
    raw_read, raw_good, lifetime = aula_native_times(text)
    read = native_utc(raw_read)[1] if raw_read is not None else None
    good = native_utc(raw_good)[1] if raw_good is not None else None
    for time in (read, good):
        if time is not None and time > stamp:
            raise ValueError('future AULA observation')
    if sample.percent is not None and (
            not sample.known or not sample.present or sample.cache_active
            or read is None or sample.last_good != sample.percent
            or good != read or sample.failures):
        raise ValueError('inconsistent fresh AULA measurement')
    if (sample.last_good is None) != (good is None):
        raise ValueError('inconsistent AULA last-good sample')
    if read is not None and good is not None and good > read:
        raise ValueError('future AULA last-good sample')
    if sample.cache_active and (
            not sample.known or not sample.present or sample.percent is not None
            or sample.last_good is None or good is None
            or read is None or not sample.failures or not 0 < lifetime <= 24
            or not 0 <= elapsed_ticks(good, read) < lifetime * 36000000000):
        raise ValueError('inconsistent AULA cache')
    return {'state': 'fresh' if sample.percent is not None else
            'cached' if sample.cache_active else 'not_checked' if read is None
            and not sample.known else 'unavailable',
            'fresh_percent': sample.percent, 'last_good_percent': sample.last_good,
            'last_good_utc': sample.last_good_at.isoformat() if sample.last_good_at else None,
            'last_read_utc': sample.last_read.isoformat() if sample.last_read else None,
            'failures': sample.failures, 'receiver_present': sample.present if sample.known else None}


def ready_observation(text: str, normalized: dict) -> dict | None:
    """Require the existing narrow full-matrix validation, not a summary label."""
    if text.splitlines()[0] != FULL:
        return None
    if normalized['active_capture']['outcome'] == 'receiver_absent':
        return {'matrix_field': None, 'ordinary_field': None, 'conflict': False}
    matrix = parse_matrix(text)
    if matrix[0] > datetime.fromisoformat(normalized['snapshot_utc']):
        raise ValueError('matrix timestamp after snapshot')
    ordinary, conflict = disagreement(text, matrix)
    return {'matrix_field': matrix[1], 'ordinary_field': ordinary, 'conflict': conflict}


F7_GATES = frozenset((
    'Unrecognized', 'KeyboardOnly', 'InvalidStatus', 'ReadUnavailable',
    'Offline', 'CannotSend', 'RadioBoot', 'ZeroField', 'OutOfRange', 'Accepted',
))
F7_LABEL = 'F7 policy gate: '
WIN_GET = re.compile(r'SET F7 / GET 05 \(\d+ bytes\): OK; .*')
APPLE_GET = re.compile(r'05\.get\.result=0x00000000 length=(?:[0-9]|[1-5][0-9]|6[0-7])')


def gate_sequences(block: str, apple: bool) -> dict:
    """Summarize attached policy labels, not raw fields or physical states."""
    counts: Counter = Counter()
    transitions: Counter = Counter()
    previous = None
    pending = False
    scoped = False
    for raw in block.splitlines():
        line = raw.strip()
        if line.startswith(('Interface:', '[Receiver #', 'STEP: collection.open')):
            previous, pending, scoped = None, False, True
        if line.startswith(('SET F7 / GET', '05.get.result=', 'SET F7 (', 'SET F7 OK; GET',
                            'STEP: F7.set.', 'F7.set.length=')):
            if pending or line.startswith(('SET F7 (', 'SET F7 OK; GET')):
                previous = None
            if line.startswith('F7.set.length=') and not line.endswith('result=0x00000000'):
                previous = None
            pending = bool(scoped and (APPLE_GET if apple else WIN_GET).fullmatch(line))
            if not pending and not line.startswith(('STEP: F7.set.', 'F7.set.length=')):
                previous = None
        if not line.startswith(F7_LABEL):
            if pending and not ((APPLE_GET if apple else WIN_GET).fullmatch(line)
                                or (apple and line.startswith('05.reply.first_bytes='))):
                previous, pending = None, False
            continue
        gate = line[len(F7_LABEL):]
        if not pending or gate not in F7_GATES:
            raise ValueError('invalid or orphan F7 classification')
        counts[gate] += 1
        if previous is not None and gate != previous:
            transitions[(previous, gate)] += 1
        previous, pending = gate, False
    return {'reported_gate_counts': dict(sorted(counts.items())),
            'reported_transitions': [
                {'from': a, 'to': b, 'count': count}
                for (a, b), count in sorted(transitions.items())],
            'independent_verification': 'NOT_VERIFIED'}


def f7_sequences(text: str, row: dict) -> dict:
    """Keep ordinary and active traces separate and exclude interrupted capture."""
    ordinary, active = '', ''
    if row['edition'] == 'windows':
        ordinary = text.split(ORDINARY, 1)[1].split('\n\n', 1)[0]
        if text.splitlines()[0] == FULL:
            active = text.split(MATRIX, 1)[1]
    elif TRACE in text:
        active = text.split(TRACE, 1)[1]
    if row['active_capture']['outcome'] not in ('reported_valid', 'inconclusive'):
        active = ''
    return {'ordinary': gate_sequences(ordinary, False),
            'active': gate_sequences(active, row['edition'] != 'windows')}


def snapshot(text: str) -> dict:
    """Project one report without paths, raw bytes, names or inferred identity."""
    text = text.replace('\r\n', '\n').rstrip('\n')
    row = normalize(text)
    row['f7_policy_sequences'] = f7_sequences(text, row)
    stamp = capture_order(text, row)
    if row['edition'] == 'windows':
        row['aula'] = aula_observation(text, stamp)
        row['ready_clear_unverified'] = ready_observation(text, row)
    else:
        row['aula'] = None
        row['ready_clear_unverified'] = None
    return row


def timestamp_relation(before: str | None, after: str | None,
                       first_snapshot: str, second_snapshot: str) -> str:
    """Compare reported timestamps, not device identity or measurement freshness."""
    if before is None or after is None:
        return 'MISSING_TIMESTAMP'
    first, second = datetime.fromisoformat(before), datetime.fromisoformat(after)
    if (first > datetime.fromisoformat(first_snapshot)
            or second > datetime.fromisoformat(second_snapshot)):
        return 'FUTURE_TIMESTAMP'
    if first == second:
        return 'SAME_REPORTED_TIMESTAMP'
    return 'LATER_REPORTED_TIMESTAMP' if second > first else 'EARLIER_REPORTED_TIMESTAMP'


def sample_relations(before: dict, after: dict) -> dict:
    """Keep ordinary USB, AULA poll and last successful AULA evidence separate."""
    if before['edition'] != after['edition']:
        return {key: 'DIFFERENT_EDITION' for key in
                ('usb', 'aula_poll', 'aula_last_good')}
    windows = before['edition'] == 'windows'
    usb_key = 'measured_utc' if windows else 'last_verified_utc'
    first_aula, second_aula = before['aula'] or {}, after['aula'] or {}
    first_stamp, second_stamp = before['snapshot_utc'], after['snapshot_utc']
    return {
        'usb': timestamp_relation(before['usb'].get(usb_key),
                                  after['usb'].get(usb_key), first_stamp, second_stamp),
        'aula_poll': timestamp_relation(first_aula.get('last_read_utc'),
                                        second_aula.get('last_read_utc'), first_stamp, second_stamp),
        'aula_last_good': timestamp_relation(first_aula.get('last_good_utc'),
                                             second_aula.get('last_good_utc'), first_stamp, second_stamp),
    }


def change(before: dict, after: dict) -> dict:
    """Describe observable states only, never infer physical connection mode."""
    first, second = before['usb']['state'], after['usb']['state']
    a = before['ready_clear_unverified']
    b = after['ready_clear_unverified']
    field = 'NOT_COMPARABLE'
    if a and b and not a['conflict'] and not b['conflict']:
        if a['matrix_field'] is not None and b['matrix_field'] is not None:
            field = 'UNCHANGED' if a['matrix_field'] == b['matrix_field'] else 'CHANGED'
    old_aula, new_aula = before['aula'], after['aula']
    return {'from_utc': before['snapshot_utc'], 'to_utc': after['snapshot_utc'],
            'usb_state_before': first, 'usb_state_after': second,
            'unverified_field_change': field, 'identity_binding': 'NOT_VERIFIED',
            'same_edition': before['edition'] == after['edition'],
            'reported_sample_timestamp_relations': sample_relations(before, after),
            'aula_state_before': old_aula['state'] if old_aula else None,
            'aula_state_after': new_aula['state'] if new_aula else None,
            'active_outcome_before': before['active_capture']['outcome'],
            'active_outcome_after': after['active_capture']['outcome']}


def capture_order(text: str, row: dict) -> tuple[datetime, int]:
    """Read original capture precision from the already validated passive header."""
    text = text.replace('\r\n', '\n').rstrip('\n')
    if row['edition'] == 'windows':
        lines = text.splitlines()
        start = lines.index(WINDOWS)
        stop = lines.index(MATRIX) if MATRIX in lines else len(lines)
        normalized, stamp = native_utc(field(lines[start:stop], 'Report UTC: '))
        if normalized != row['snapshot_utc']:
            raise ValueError('capture timestamp mismatch')
        return stamp
    return datetime.fromisoformat(row['snapshot_utc']), 0


def native_sample_relation(old: str | None, new: str | None,
                           first: tuple[datetime, int], second: tuple[datetime, int]) -> str:
    """Compare source ticks without implying a new physical measurement."""
    if old is None or new is None:
        return 'MISSING_TIMESTAMP'
    a, b = native_utc(old)[1], native_utc(new)[1]
    if a > first or b > second:
        return 'FUTURE_TIMESTAMP'
    if a == b:
        return 'SAME_REPORTED_TIMESTAMP'
    return 'LATER_REPORTED_TIMESTAMP' if b > a else 'EARLIER_REPORTED_TIMESTAMP'


def native_usb_time(text: str) -> str | None:
    """Use the same passive scope and provenance parser as the normalizer."""
    lines = text.splitlines()
    start = lines.index(WINDOWS)
    stop = lines.index(MATRIX) if MATRIX in lines else len(lines)
    block = lines[start:stop]
    provenance = windows_sample_provenance(block, block.index(ORDINARY))
    if provenance is None or provenance[0] == 'never':
        return None
    return provenance[0]


def native_aula_relations(before: str, after: str, first: tuple[datetime, int],
                          second: tuple[datetime, int]) -> dict:
    """Compare original AULA ticks only for two validated Windows sections."""
    if any('[AULA L99 last measurement]' not in t.splitlines() for t in (before, after)):
        return {}
    old_read, old_good, _ = aula_native_times(before)
    new_read, new_good, _ = aula_native_times(after)
    result = {}
    for key, old, new in (('aula_poll', old_read, new_read),
                          ('aula_last_good', old_good, new_good)):
        result[key] = native_sample_relation(old, new, first, second)
    return result


def timeline_changes(ordered: list[tuple]) -> list[dict]:
    """Build transitions without exporting original sub-microsecond timestamps."""
    result = []
    for (first, before, old_text), (second, after, new_text) in zip(ordered, ordered[1:]):
        transition = change(before, after)
        if before['edition'] == after['edition'] == 'windows':
            relations = transition['reported_sample_timestamp_relations']
            relations.update(native_aula_relations(old_text, new_text, first, second))
            relations['usb'] = native_sample_relation(
                native_usb_time(old_text), native_usb_time(new_text), first, second)
        result.append(transition)
    return result


def timeline(reports: list[str], annotations: list[dict] | None = None) -> dict:
    """Order original capture ticks; preserve normalized public JSON fields."""
    if not 2 <= len(reports) <= MAX_REPORTS:
        raise ValueError('expected two to 32 reports')
    rows = [snapshot(text) for text in reports]
    stamps = [capture_order(text, row) for text, row in zip(reports, rows)]
    if annotations is not None:
        if len(annotations) != len(rows):
            raise ValueError('annotation count mismatch')
        for row, stamp, annotation in zip(rows, stamps, annotations):
            normalized, added = native_utc(annotation['added_utc'])
            if added < stamp:
                raise ValueError('annotation predates report')
            row['owner_annotation'] = {**annotation, 'added_utc': normalized}
    if len(set(stamps)) != len(stamps):
        raise ValueError('duplicate capture timestamp')
    ordered = sorted(zip(stamps, rows, reports), key=lambda item: item[0])
    rows = [row for _, row, _ in ordered]
    return {'format': 'device-diagnostic-timeline-v1',
            'identity_binding': 'NOT_VERIFIED', 'snapshots': rows,
            'transitions': timeline_changes(ordered)}


def main(argv: list[str] | None = None) -> int:
    """Print bounded redacted JSON; fail closed without echoing input."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('reports', nargs='*', type=Path)
    parser.add_argument('--session', type=Path, help='Read one diagnostic session ZIP without extracting')
    args = parser.parse_args(argv)
    try:
        if args.session is not None:
            if args.reports:
                raise ValueError('choose archive or individual reports')
            entries = load_session(args.session, native=True)
            result = timeline([text for text, _ in entries], [entry for _, entry in entries])
        else:
            if not 2 <= len(args.reports) <= MAX_REPORTS:
                raise ValueError('invalid report count')
            result = timeline([read_report(path) for path in args.reports])
    except (OSError, ValueError, OverflowError, IndexError, TypeError,
            zipfile.BadZipFile, RuntimeError, NotImplementedError, zlib.error, RecursionError):
        print('ERROR: invalid or unsupported diagnostic timeline', file=sys.stderr)
        return 2
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
