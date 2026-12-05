#!/usr/bin/env python3
"""Normalize local Apple and Windows diagnostic snapshots without raw data."""

import argparse
from datetime import datetime
import json
from pathlib import Path
import re
import sys

from analyze_apple_diagnostics import (HEADERS, MAX_SIZE, TRACE, field, level,
                                       parse, utc)
from compare_apex_reports import read_report

WINDOWS = 'AJAZZ Battery Tray extended diagnostic report'
FULL = 'AJAZZ APEX full comparison report (one capture)'
ORDINARY = '[AJAZZ last ordinary poll — not a fresh request]'
MANUAL = '[Bluetooth manual inspection — historical, not a fresh request]'
NOT_OPEN = '[Bluetooth manual inspection — historical] Not opened this session.'
MATRIX = '[Fresh APEX protocol matrix — full vendor buffers]'
BETA60 = '0.3.0-beta.60+1f1448d5c83c4dafcfa95d90a5b75c8b3776fdb7'
FALLBACK = '[Bluetooth fallback state]'


def windows_utc(value: str) -> str | None:
    """Accept .NET UTC precision, truncating the seventh fractional digit."""
    if value == 'never':
        return None
    value = re.sub(r'(\.\d{6})\d(?=Z$|\+00:00$)', r'\1', value)
    return utc(value)


def native_utc(value: str) -> tuple[str, tuple[datetime, int]]:
    """Retain native 100 ns ordering alongside normalized microsecond UTC."""
    match = re.fullmatch(
        r'[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}'
        r'(?:\.([0-9]{1,7}))?(?:Z|\+00:00)', value)
    if match is None:
        raise ValueError('invalid native UTC timestamp')
    normalized = windows_utc(value)
    if normalized is None:
        raise ValueError('invalid native UTC timestamp')
    fraction = (match[1] or '').ljust(7, '0')
    return normalized, (datetime.fromisoformat(normalized), int(fraction[6]))


def elapsed_ticks(first: tuple[datetime, int], second: tuple[datetime, int]) -> int:
    """Return exact signed 100 ns duration between timezone-aware instants."""
    delta = second[0] - first[0]
    return ((delta.days * 86400 + delta.seconds) * 1000000
            + delta.microseconds) * 10 + second[1] - first[1]


def windows_sample_age(percent: int | None, measured: str, snapshot: str) -> dict:
    """Classify exact reported age in integer ticks without changing the schema."""
    if percent is None:
        status = 'NO_REPORTED_PERCENT'
    elif measured == 'never':
        status = 'MISSING_TIMESTAMP'
    else:
        _, (sample, sample_tick) = native_utc(measured)
        _, (capture_time, capture_tick) = native_utc(snapshot)
        ticks = elapsed_ticks((sample, sample_tick), (capture_time, capture_tick))
        if ticks < 0:
            status = 'FUTURE_TIMESTAMP'
        elif ticks > 3000000000:
            status = 'EXPIRED'
        elif ticks == 3000000000:
            status = 'BOUNDARY_UNCERTAIN'
        else:
            status = 'WITHIN_REPORTED_WINDOW'
    return {'freshness_at_snapshot': status,
            'reported_age_eligible_percent': (
                percent if status == 'WITHIN_REPORTED_WINDOW' else None)}


def windows_level(value: str, minimum: int) -> int | None:
    """Decode only an explicit percentage, not the unverified vendor field."""
    return level('unknown' if value == 'unavailable' else value + '%', minimum)


def windows_sample_provenance(lines: list[str], offset: int) -> tuple[str, bool] | None:
    """Validate the typed USB provenance in its original passive report scope."""
    prefix = 'USB sample UTC: '
    matches = [i for i, line in enumerate(lines) if line.startswith(prefix)]
    if not matches:
        return None
    if matches != [offset + 4]:
        raise ValueError('invalid USB sample provenance location')
    match = re.fullmatch(r'USB sample UTC: ([^;]+); scheduled: (True|False)', lines[offset + 4])
    if not match:
        raise ValueError('invalid USB sample provenance')
    if match[1] != 'never':
        native_utc(match[1])
    return match[1], match[2] == 'True'


def windows_sample(lines: list[str], offset: int, percent: int | None, snapshot: str) -> dict:
    """Treat batch completion as historical, never a measurement timestamp."""
    provenance = windows_sample_provenance(lines, offset)
    if provenance is None:
        return {'measured_utc': None, 'scheduled': None,
                'freshness_at_snapshot': 'MEASUREMENT_NOT_EXPORTED',
                'reported_age_eligible_percent': None}
    raw, scheduled = provenance
    measured = windows_utc(raw)
    age = windows_sample_age(percent, raw, snapshot)
    if scheduled and percent is not None:
        age = {'freshness_at_snapshot': 'SCHEDULED_NOT_FRESH',
               'reported_age_eligible_percent': None}
    return {'measured_utc': measured, 'scheduled': scheduled, **age}


def windows_usb(lines: list[str], snapshot: str) -> dict:
    """Read the three fixed ordinary-poll fields, never the fresh matrix."""
    if lines.count(ORDINARY) != 1:
        raise ValueError('missing or duplicate ordinary poll')
    offset = lines.index(ORDINARY)
    block = lines[offset + 1:offset + 4]
    if len(block) != 3 or not block[0].startswith('Completed UTC: '):
        raise ValueError('invalid ordinary poll layout')
    presence = re.fullmatch(r'Receiver present: (True|False|unknown); presence known: (True|False|unknown)', block[1])
    battery = re.fullmatch(r'Battery: (unavailable|\d+); status: .+', block[2])
    if not presence or not battery:
        raise ValueError('invalid ordinary poll fields')
    stamp = windows_utc(block[0].removeprefix('Completed UTC: '))
    percent = windows_level(battery[1], 1)
    known = presence[2] == 'True'
    present = presence[1] == 'True' if known else None
    if (known and presence[1] == 'unknown') or (
            percent is not None and (present is not True or stamp is None)):
        raise ValueError('inconsistent ordinary poll')
    state = ('valid' if percent is not None else 'unavailable' if present is True
             else 'absent' if present is False else 'unknown')
    return {'state': state, 'percent': percent, 'completed_utc': stamp,
            'receiver_present': present, **windows_sample(lines, offset, percent, snapshot)}


def manual_observation(value: str) -> dict | None:
    """Keep historical typed source separate from the last direct GATT."""
    if value == 'never':
        return None
    match = re.fullmatch(r'[^;]+; transport=(BLE|Classic); battery=(unavailable|\d+); source=(Unavailable|DirectGatt|WindowsCached); completed UTC=([^;]+); historical=true', value)
    if not match:
        raise ValueError('invalid manual observation')
    transport, battery, source, stamp = match.groups()
    percent = windows_level(battery, 0)
    completed = windows_utc(stamp)
    if (completed is None or (source == 'Unavailable') != (percent is None)
            or (source == 'DirectGatt' and transport != 'BLE')):
        raise ValueError('inconsistent manual observation')
    return {'transport': transport, 'source': source, 'percent': percent,
            'completed_utc': completed}


def windows_gatt(lines: list[str], legacy_beta60: bool = False) -> dict:
    """Parse one historical inspector section or explicit not-open state."""
    if lines.count(NOT_OPEN) == 1 and MANUAL not in lines:
        return {'pending': None, 'last_manual': None, 'last_direct': None}
    if (legacy_beta60 and MANUAL not in lines and NOT_OPEN not in lines
            and lines.count(FALLBACK) == 1
            and not any(line.startswith('[Bluetooth manual inspection') for line in lines)):
        return {'pending': None, 'last_manual': None, 'last_direct': None,
                'evidence': 'NOT_EXPORTED_IN_LEGACY_REPORT'}
    if lines.count(MANUAL) != 1 or NOT_OPEN in lines:
        raise ValueError('missing or duplicate manual inspector')
    block = lines[lines.index(MANUAL) + 1:]
    pending = field(block, 'Manual operation pending: ')
    if pending not in ('True', 'False'):
        raise ValueError('invalid manual pending')
    manual = manual_observation(field(block, 'Last manual result: '))
    direct = manual_observation(field(block, 'Last direct GATT result: '))
    if direct is not None and direct['source'] != 'DirectGatt':
        raise ValueError('direct GATT section has non-direct source')
    return {'pending': pending == 'True', 'last_manual': manual,
            'last_direct': direct}


def parse_windows(text: str) -> dict:
    """Accept one known extended or full Windows report, never raw buffers."""
    lines = text.splitlines()
    if (lines[0] not in (WINDOWS, FULL) or lines.count(WINDOWS) != 1
            or lines.count(FULL) != int(lines[0] == FULL)
            or any(line in HEADERS for line in lines) or lines.count(MATRIX) > 1):
        raise ValueError('invalid Windows report framing')
    start = lines.index(WINDOWS)
    stop = lines.index(MATRIX) if MATRIX in lines else len(lines)
    if not start < stop or (lines[0] == FULL) != (MATRIX in lines):
        raise ValueError('inconsistent full capture framing')
    block = lines[start:stop]
    schema = [line for line in block if line.startswith('Report schema: ')]
    if schema not in ([], ['Report schema: windows-extended-v1']):
        raise ValueError('unsupported Windows schema')
    version = field(block, 'App version: ')
    beta60 = not schema and version == BETA60
    raw_stamp = field(block, 'Report UTC: ')
    stamp, _ = native_utc(raw_stamp)
    return {'schema': 'windows-extended-v1' if schema else 'windows-extended-legacy',
            'edition': 'windows', 'snapshot_utc': stamp, 'usb': windows_usb(block, raw_stamp),
            'manual_gatt': windows_gatt(block, beta60), 'active_trace_present': MATRIX in lines,
            'identity_binding': 'NOT_VERIFIED', 'simultaneous': 'NOT_VERIFIED'}


def capture(outcome: str, percent: int | None = None) -> dict:
    """Represent reported capture status, never independently verified telemetry."""
    return {'outcome': outcome, 'reported_percent': percent,
            'independent_verification': 'NOT_VERIFIED'}


def apple_capture(text: str, edition: str) -> dict:
    """Read only bounded terminal fields; incomplete status takes precedence."""
    _, marker, trace = text.partition(TRACE)
    if not marker:
        return capture('not_requested')
    lines = trace.splitlines()
    interrupted = any(line.startswith(('INCOMPLETE:', 'TIMEOUT:', 'FAIL:',
                                        'Diagnostic outcome:', '[Output truncated]')) for line in lines)
    if interrupted:
        if any(line.startswith('INCOMPLETE: cancelled;') or
               line == 'Diagnostic outcome: cancelled' for line in lines):
            return capture('cancelled')
        if any(line.startswith(('INCOMPLETE: timeout;', 'TIMEOUT:')) or
               line == 'Diagnostic outcome: timeout' for line in lines):
            return capture('timeout')
        return capture('incomplete')
    if edition == 'high-sierra':
        return legacy_capture(lines)
    return universal_capture(lines)


def universal_capture(lines: list[str]) -> dict:
    """Require one coherent rendered Universal terminal state and timing."""
    states = [line.removeprefix('Battery status: ') for line in lines
              if line.startswith('Battery status: ')]
    values = [line.removeprefix('Verified battery: ') for line in lines
              if line.startswith('Verified battery: ')]
    if (not lines or not re.fullmatch(r'Elapsed ms: \d{1,10}', lines[-1])
            or len(states) != 1):
        return capture('unrecognized')
    if states == ['battery'] and len(values) == 1:
        value = level(values[0], 1)
        if value is not None:
            return capture('reported_valid', value)
    if states == ['absent'] and not values:
        return capture('receiver_absent')
    if states[0] in ('unknown', 'unsupported', 'unavailable') and not values:
        return capture('inconclusive')
    return capture('unrecognized')


def legacy_capture(lines: list[str]) -> dict:
    """Require a matching High Sierra process result and terminal battery."""
    codes = [line.removeprefix('Diagnostic exit: ') for line in lines
             if line.startswith('Diagnostic exit: ')]
    values = [line.removeprefix('PASS: battery=') for line in lines
              if line.startswith('PASS: battery=')]
    if (len(codes) != 1 or not lines or
            not re.fullmatch(r'Elapsed ms: \d{1,10}', lines[-1])):
        return capture('unrecognized')
    if codes == ['124']:
        return capture('timeout')
    if codes == ['125']:
        return capture('cancelled')
    if codes == ['0'] and len(values) == 1:
        value = level(values[0], 1)
        if value is not None:
            return capture('reported_valid', value)
    if codes == ['2'] and not values:
        return capture('inconclusive')
    return capture('unrecognized')


def windows_capture(text: str) -> dict:
    """Inspect only the reviewed fresh summary, never the vendor buffers."""
    lines = text.splitlines()
    if lines[0] != FULL:
        if '[Fresh APEX protocol matrix] NOT_RUN: worker timed out.' in lines:
            return capture('timeout')
        if '[Fresh APEX protocol matrix] unavailable.' in lines:
            return capture('incomplete')
        return capture('not_reported')
    prefix = lines[:lines.index(WINDOWS)]
    matches = [line for line in prefix if line.startswith('Fresh enumeration known=')]
    if len(matches) != 1:
        return capture('unrecognized')
    match = re.fullmatch(r'Fresh enumeration known=(True|False); receiver count=(\d{1,5}); first valid battery=(unavailable|\d{1,3})', matches[0])
    if not match:
        return capture('unrecognized')
    known, count, battery = match.groups()
    value = windows_level(battery, 1)
    if value is None:
        if known == 'True' and int(count) == 0:
            matrix = lines[lines.index(MATRIX) + 1:]
            if [line for line in matrix if line.strip()] == ['Matching MI_02 paths: 0']:
                return capture('receiver_absent')
            return capture('unrecognized')
        return capture('inconclusive')
    if known == 'True' and int(count) > 0:
        return capture('reported_valid', value)
    return capture('unrecognized')


def normalize(text: str) -> dict:
    """Dispatch by exact report title and emit a common evidence envelope."""
    text = text.replace('\r\n', '\n').rstrip('\n')
    if not text or '\r' in text or '\x00' in text:
        raise ValueError('invalid report framing')
    title = text.split('\n', 1)[0]
    if title in HEADERS:
        if len(text.encode('utf-8')) > MAX_SIZE:
            raise ValueError('Apple report exceeds size budget')
        result = parse(text)
        active = apple_capture(text, result['edition'])
    else:
        result = parse_windows(text)
        active = windows_capture(text)
    return {'format': 'device-diagnostics-summary-v1', **result,
            'active_capture': active}


def main(argv: list[str] | None = None) -> int:
    """Normalize one local file without publishing identifiers or raw trace."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('report', type=Path)
    args = parser.parse_args(argv)
    try:
        result = normalize(read_report(args.report))
    except (OSError, ValueError, OverflowError, IndexError):
        print('ERROR: invalid or unsupported diagnostic report', file=sys.stderr)
        return 2
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
