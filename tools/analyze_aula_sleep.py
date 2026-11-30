#!/usr/bin/env python3
"""Compare existing AULA L99 clipboard or extended reports without USB access."""

import argparse
from dataclasses import dataclass
from datetime import datetime
import math
from pathlib import Path
import re

from normalize_device_diagnostics import elapsed_ticks
from run_offline_qa import read_evidence

CACHE_FIELDS = re.compile(
    r"^Last successful battery: (?P<level>unavailable|\d+); "
    r"UTC: (?P<time>[^;]+); "
    r"Consecutive no-reply polls: (?P<failures>\d+); "
    r"Cache lifetime hours: (?P<lifetime>\d+(?:\.\d+)?); "
    r"Display cache active: (?P<active>True|False)$"
)


@dataclass(frozen=True)
class Summary:
    """Fields copied by the AULA L99 diagnostic menu."""

    version: str
    automatic: bool
    present: bool
    known: bool
    percent: int | None
    last_read: datetime | None
    last_good: int | None
    last_good_at: datetime | None
    failures: int
    cache_active: bool
    cache_lifetime: float

    last_read_tick: int = 0
    last_good_tick: int = 0

    @property
    def read_order(self) -> tuple[datetime, int] | None:
        """Keep the native tick next to the existing datetime field."""
        return (self.last_read, self.last_read_tick) if self.last_read is not None else None

    @property
    def good_order(self) -> tuple[datetime, int] | None:
        """Return the exact last-good instant, if exported."""
        return (self.last_good_at, self.last_good_tick) if self.last_good_at is not None else None


def parse_bool(value: str) -> bool:
    """Require a confirmed boolean rather than a missing device state."""
    if value not in {"True", "False"}:
        raise ValueError("expected True or False")
    return value == "True"


def parse_level(value: str) -> int | None:
    """Validate a battery value without interpreting zero as a reading."""
    if value == "unavailable":
        return None
    if not value.isdecimal() or not 1 <= int(value) <= 100:
        raise ValueError("battery outside verified 1..100 range")
    return int(value)


def parse_cache_lifetime(value: str) -> float:
    """Accept only finite positive durations; policy is checked separately."""
    hours = float(value)
    if not math.isfinite(hours) or hours <= 0:
        raise ValueError("invalid AULA cache lifetime")
    return hours


def parse_time(value: str) -> datetime | None:
    """Reject ambiguous timestamps and normalize for safe comparisons."""
    if value == "never":
        return None
    try:
        result = datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError as error:
        raise ValueError("invalid ISO timestamp") from error
    if result.tzinfo is None or result.utcoffset() is None:
        raise ValueError("timestamp missing UTC offset")
    return result


def parse_time_parts(value: str) -> tuple[datetime | None, int]:
    """Validate an ISO timestamp and retain its seventh fractional digit."""
    if value == 'never':
        return None, 0
    match = re.fullmatch(
        r'[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}'
        r'(?:\.([0-9]{1,7}))?(?:Z|[+-](?:[01][0-9]|2[0-3]):[0-5][0-9])', value)
    if match is None:
        raise ValueError('invalid ISO timestamp')
    return parse_time(value), int((match[1] or '').ljust(7, '0')[6])


def extended_presence(presence: re.Match, stamp: str, level: str,
                      cache: str) -> tuple[str, str]:
    """Recognize the exact not-yet-polled extended emitter state."""
    present, known = presence.groups()
    if present == "unknown" or known == "unknown":
        if (present, known, stamp, level, cache) != (
                "unknown", "unknown", "never", "unavailable",
                "Last successful battery: unavailable; UTC: never; "
                "Consecutive no-reply polls: 0; Cache lifetime hours: 24; "
                "Display cache active: False"):
            raise ValueError("inconsistent unchecked AULA measurement")
        present, known = "False", "False"
    return present, known


def reject_extended_duplicates(lines: list[str]) -> None:
    """Reject repeated AULA fields before the next extended-report section."""
    prefixes = ("Auto monitoring:", "Receiver present:", "Battery:",
                "Last successful battery:")
    for line in lines:
        if line.startswith("[") and line.endswith("]"):
            break
        if line.startswith(prefixes):
            raise ValueError("Duplicate extended AULA field")


def extended_summary(data: str) -> str:
    """Project only allowlisted AULA fields from one extended report."""
    lines = data.splitlines()
    heading = "[AULA L99 last measurement]"
    title = "AJAZZ Battery Tray extended diagnostic report"
    if lines.count(heading) != 1 or lines.count(title) != 1:
        raise ValueError("expected one extended AULA report")
    begin = lines.index(title)
    end = lines.index(heading)
    if begin >= end:
        raise ValueError("invalid extended report order")
    versions = [line.removeprefix("App version: ") for line in lines[begin:end]
                if line.startswith("App version: ")]
    block = lines[end + 1:end + 5]
    if len(versions) != 1 or len(block) != 4:
        raise ValueError("missing extended AULA fields")
    auto = re.fullmatch(
        r"Auto monitoring: (True|False); interval(?:=|: )\d+s; UTC: (.+)", block[0])
    presence = re.fullmatch(
        r"Receiver present: (True|False|unknown); presence known: (True|False|unknown)",
        block[1])
    level = re.fullmatch(r"Battery: (unavailable|\d+); status: .+", block[2])
    if not auto or not presence or not level or not CACHE_FIELDS.fullmatch(block[3]):
        raise ValueError("malformed extended AULA fields")
    reject_extended_duplicates(lines[end + 5:])
    present, known = extended_presence(presence, auto[2], level[1], block[3])
    return "\n".join([
        "AULA L99 2.4 GHz experimental battery check",
        f"Version: {versions[0]}",
        f"Automatic monitoring enabled: {auto[1]}",
        f"Receiver present: {present}",
        f"Presence known: {known}",
        f"Battery percentage: {level[1]}",
        f"Last read UTC: {auto[2]}",
        block[3],
    ])


def clipboard_fields(lines: list[str]) -> tuple[dict[str, str], re.Match]:
    """Read each required clipboard field and cache row exactly once."""
    required = ("Version", "Automatic monitoring enabled", "Receiver present",
                "Presence known", "Battery percentage", "Last read UTC")
    fields = {}
    cache_rows = []
    for line in lines[1:]:
        if line.startswith("Last successful battery:"):
            cache_rows.append(line)
            continue
        name, separator, value = line.partition(": ")
        if separator and name in required:
            if name in fields:
                raise ValueError("Duplicate AULA summary field")
            fields[name] = value
    if len(cache_rows) != 1 or not (cache := CACHE_FIELDS.fullmatch(cache_rows[0])):
        raise ValueError("Expected one valid AULA cache/status row")
    if any(name not in fields for name in required):
        raise ValueError("required AULA summary field is missing")
    return fields, cache


def parse_summary(data: str) -> Summary:
    """Parse only known exported fields, never paths or serial numbers."""
    if "[AULA L99 last measurement]" in data.splitlines():
        data = extended_summary(data)
    lines = data.strip().splitlines()
    if not lines or lines[0] != "AULA L99 2.4 GHz experimental battery check":
        raise ValueError("not an AULA L99 clipboard summary")
    fields, cache = clipboard_fields(lines)
    if not fields["Version"].strip():
        raise ValueError("missing AULA application version")
    read, read_tick = parse_time_parts(fields["Last read UTC"])
    good, good_tick = parse_time_parts(cache["time"])
    return Summary(
        version=fields["Version"],
        automatic=parse_bool(fields["Automatic monitoring enabled"]),
        present=parse_bool(fields["Receiver present"]),
        known=parse_bool(fields["Presence known"]),
        percent=parse_level(fields["Battery percentage"]),
        last_read=read,
        last_good=parse_level(cache["level"]),
        last_good_at=good,
        failures=int(cache["failures"]),
        cache_active=parse_bool(cache["active"]),
        cache_lifetime=parse_cache_lifetime(cache["lifetime"]),
        last_read_tick=read_tick,
        last_good_tick=good_tick,
    )


def check_awake(value: Summary) -> tuple[str, str]:
    """Require a confirmed fresh reading before evaluating standby."""
    if not value.automatic:
        return "NOT OBSERVED", "automatic monitoring was disabled"
    if not value.known or not value.present:
        return "NOT OBSERVED", "receiver presence was not confirmed"
    if value.percent is None or value.last_read is None:
        return "NOT OBSERVED", "initial fresh battery reply is unavailable"
    if value.last_good != value.percent or value.last_good_at is None:
        return "FAIL", "fresh battery and last-good cache disagree"
    if value.failures != 0:
        return "FAIL", "fresh initial sample retained failure counter"
    if value.good_order != value.read_order or value.cache_active:
        return "FAIL", "fresh measurement must match its last-good timestamp"
    return "PASS", "initial fresh reading and timestamp confirmed"


def check_sleep(awake: Summary, value: Summary) -> tuple[str, str]:
    """Never claim standby was observed when the receiver still replies."""
    if value.last_read is None or awake.last_read is None:
        return "NOT OBSERVED", "sleep checkpoint has no poll time"
    if value.read_order <= awake.read_order:
        return "FAIL", "sleep checkpoint has no newer poll timestamp"
    if value.percent is not None:
        return "NOT OBSERVED", "keyboard still returned a fresh battery reply"
    if value.last_good != awake.last_good or (
            value.good_order != awake.good_order):
        return "FAIL", "last verified sample was lost or replaced"
    if not value.known:
        if value.cache_active:
            return "FAIL", "cached value exposed with unknown receiver presence"
        return "NOT OBSERVED", "USB presence unknown; hidden cache retained"
    if not value.present:
        return "NOT OBSERVED", "receiver was confirmed disconnected"
    if value.failures == 0:
        return "FAIL", "no reply recorded without increasing failure counter"
    if value.last_good_at is None or value.last_good is None:
        return ("FAIL", "cache displayed without a verified sample") if value.cache_active else (
            "NOT OBSERVED", "no initial verified sample to retain")
    age = elapsed_ticks(value.good_order, value.read_order)
    if age <= 0:
        return "FAIL", "no-reply poll must follow last good sample"
    if value.cache_lifetime != 24:
        return "NOT OBSERVED", "unexpected cache lifetime"
    if age >= 24 * 3600 * 10000000:
        if value.cache_active:
            return "FAIL", "expired battery cache is still displayed"
        return "NOT OBSERVED", "sleep exceeded cache lifetime"
    if not value.cache_active:
        return "FAIL", "verified receiver with valid cache did not display it"
    return "PASS", "sleep shows timestamped cached sample, not fresh charge"


def check_recovery(sleep: Summary, value: Summary) -> tuple[str, str]:
    """Only a new verified measurement counts as recovery."""
    if not value.known or not value.present or value.percent is None:
        return "FAIL", "no fresh reply after the keyboard was awakened"
    if value.last_read is None or value.last_good_at is None:
        return "FAIL", "recovered reading has no measurement timestamp"
    if sleep.last_read is not None and value.read_order <= sleep.read_order:
        return "FAIL", "recovery has no newer poll timestamp"
    if value.good_order != value.read_order or (
            value.last_good != value.percent):
        return "FAIL", "recovery has no new matching last-good measurement"
    if value.cache_active or value.failures != 0:
        return "FAIL", "recovery retained cached flag or failure counter"
    return "PASS", "a new verified reading and zero failures are visible"


def analyze(awake: Summary, sleep: Summary,
            recovered: Summary) -> tuple[str, list[tuple[str, str, str]]]:
    """Evaluate fresh, sleep and wake states without claiming HID proof."""
    checks = [
        ("AWAKE", *check_awake(awake)),
        ("SLEEP", *check_sleep(awake, sleep)),
        ("RECOVERED", *check_recovery(sleep, recovered)),
    ]
    if len({awake.version, sleep.version, recovered.version}) != 1:
        checks.append(("VERSION", "NOT OBSERVED",
                       "reports from different application versions"))
    if not all(item.automatic for item in (awake, sleep, recovered)):
        checks.append(("SETTINGS", "NOT OBSERVED",
                       "automatic monitoring was not enabled throughout"))
    if any(item.cache_lifetime != 24 for item in (awake, recovered)):
        checks.append(("CACHE POLICY", "NOT OBSERVED",
                       "unexpected cache lifetime in awake or recovered report"))
    result = ("FAIL" if any(item[1] == "FAIL" for item in checks) else
              "NOT OBSERVED" if any(item[1] == "NOT OBSERVED" for item in checks)
              else "PASS")
    if awake.last_good_at and recovered.last_good_at and (
            recovered.good_order <= awake.good_order):
        checks.append(("TIMELINE", "FAIL", "recovery has no newer good sample"))
        result = "FAIL"
    return result, checks


def check_cached_pair(value: Summary) -> tuple[str, str]:
    """Validate cached state without inventing an awake checkpoint."""
    if value.cache_active and (not value.known or not value.present):
        return "FAIL", "cache displayed without confirmed receiver presence"
    if value.percent is not None or not value.known or not value.present:
        return "NOT OBSERVED", "confirmed no-reply receiver not observed"
    if value.last_read is None or value.last_good_at is None or value.last_good is None:
        return "FAIL", "cached sample or timestamp missing"
    age = elapsed_ticks(value.good_order, value.read_order)
    if age <= 0 or value.failures == 0:
        return "FAIL", "no-reply poll must follow the last good sample"
    if value.cache_lifetime != 24:
        return "NOT OBSERVED", "unexpected cache lifetime"
    if age >= 24 * 3600 * 10000000:
        return ("FAIL", "expired cache displayed") if value.cache_active else (
            "NOT OBSERVED", "cache expired")
    if not value.cache_active:
        return "FAIL", "eligible cache not displayed"
    return "PASS", "timestamped last-good cache visible"


def analyze_pair(sleep: Summary, recovered: Summary
                 ) -> tuple[str, list[tuple[str, str, str]]]:
    """Evaluate only two observed states; never return full acceptance."""
    if (sleep.version != recovered.version or
            not (sleep.automatic and recovered.automatic)):
        return "NOT OBSERVED", [("SETTINGS", "NOT OBSERVED",
                                 "versions or monitoring differ")]
    cached = check_cached_pair(sleep)
    checks = [("SLEEP", *cached)]
    if cached[0] == "PASS":
        checks.append(("RECOVERED", *check_recovery(sleep, recovered)))
    if recovered.cache_lifetime != 24:
        checks.append(("CACHE POLICY", "NOT OBSERVED",
                       "unexpected cache lifetime in recovered report"))
    checks.append(("AWAKE", "NOT OBSERVED", "independent initial report missing"))
    if any(item[1] == "FAIL" for item in checks):
        return "FAIL", checks
    return "NOT OBSERVED", checks


def read_file(path: Path) -> Summary:
    """Read a bounded, local-only clipboard export as UTF-8."""
    return parse_summary(read_evidence(path, 65536).decode("utf-8-sig"))


def main() -> int:
    """Return PASS=0, FAIL=1, NOT OBSERVED=2, invalid input=1."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--awake", type=Path,
                        help="Initial fresh report; omit for partial analysis")
    parser.add_argument("--asleep", type=Path, required=True)
    parser.add_argument("--recovered", type=Path, required=True)
    args = parser.parse_args()
    try:
        sleep, recovered = (read_file(path) for path in (args.asleep, args.recovered))
        if args.awake is None:
            result, checks = analyze_pair(sleep, recovered)
        else:
            result, checks = analyze(read_file(args.awake), sleep, recovered)
    except (OSError, UnicodeError, ValueError) as error:
        print(f"FAIL: cannot evaluate AULA summaries: {type(error).__name__}")
        return 1
    for name, status, message in checks:
        print(f"{name}: {status} — {message}")
    print(f"SUMMARY: {result}")
    print("Receiver identity and HID bytes cannot be proven from clipboard summaries.")
    return {"PASS": 0, "FAIL": 1, "NOT OBSERVED": 2}[result]


if __name__ == "__main__":
    raise SystemExit(main())
