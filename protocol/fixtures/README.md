# Shared protocol fixtures

Versioned sample replies used to check that every decoder gives the same
answer for the same bytes. They are test data only. A pass here is not
proof that a real device works.

## Files

| File | Used by |
| --- | --- |
| `dock_battery_replies.json` | Real AJ159 dock captures (Linux and Windows) from PR 402. Own simple format (`replies`, `percent`, `last_known`). Read by `linux/tests` (Python), `tests/AjazzBatteryTray.Tests` (C#) and `rust/crates/ajazz-protocol` (Rust). |
| `apex_feature_reports.v2.json` | APEX receiver rule cases (synthetic and sanitized captures) with exact reason texts and trust outcome. `tests/AjazzBatteryTray.Tests` (C#) and `rust/crates/ajazz-protocol` (Rust). |
| `aula_l99_battery_replies.v1.json` | AULA L99 dongle replies and the one approved request. Same readers. The C# parser gives no reason text, so C# compares only the percent; Rust also compares the reason. |

The two corpus files (`apex_...` and `aula_...`) use the format below. The AULA file also has
`approved_request`: the exact bytes of the only request the app may send.
Both readers check that their request builder produces these bytes.

## Format

Top level:

- `schema`, `version`: name and version of this format. Readers refuse
  any other value.
- `reference_parser`: the implementation whose results are expected.
- `provenance_values`: allowed values for a case's `provenance`.
- `outcome_values`: meaning of each `expected.outcome` value.
- `cases`: list of cases.

Each case:

| Field | Meaning |
| --- | --- |
| `id` | Stable, unique name such as `apex-v1-012`. Never reuse an ID; the `v1` in old IDs stays even when the file version changes. |
| `title` | One line saying what the case checks. |
| `bytes` | Reply bytes in hex, separated by spaces, report ID first. Empty text means an empty reply. |
| `provenance` | `synthetic` (written by hand) or `sanitized-owner-capture` (real reply prefix with nothing that identifies a device). |
| `origin` | Where the case came from, usually an existing test. |
| `expected.battery_percent` | Accepted percentage, or `null` when nothing may be shown. |
| `expected.reason` | Exact diagnostic text from the reference parser. Must not be empty. |
| `expected.outcome` | `trusted` (may be shown), `baseline-only` (the Windows parser accepts it, but it must not be shown; open blocker) or `rejected` (percent must be `null`). |
| `known_drift` | Optional. How another implementation behaves differently today. |

## Adding a case

1. Remove serial numbers, MAC addresses, device paths and anything else
   that identifies a device before you add real bytes.
2. Add the case with a new ID at the end of `cases`.
3. Run both checks:

   ```sh
   (cd rust && cargo test --workspace --locked)
   dotnet run -c Release --project tests/AjazzBatteryTray.Tests/AjazzBatteryTray.Tests.csproj
   ```

Both checks fail when the case list is empty or when an expected field
is missing or malformed, so a broken file can never pass by accident.

Changing what an existing case expects changes the decoding rules. Do it
in its own reviewed change, together with the parser change.
