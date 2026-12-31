# Proposed Rust core architecture (ADR)

Update 2026-12-31: the core and a full Rust tray are in `main` as an
experiment. On Windows and High Sierra the Rust program takes the place of the
old app instead of being connected to it; see the
[development plan](NEXT_DEVELOPMENT_PLAN.md#1-where-the-project-stands-2026-12-31).
The text below is the original proposal.

Status: PROPOSED, 2026-12-18. Decision gate: after the read-only PoC and
comparative validation. No production runtime dependency or default changes
are introduced here.

## Context

Windows uses C#/.NET/WinForms, macOS 13+ uses Swift/AppKit, High Sierra Intel
uses Objective-C/AppKit, and #402 introduces Python/PyQt6/Linux CLI/Plasma.
Protocol, polling, battery state, history, UI and alert logic differ across
implementations. In main, TrayAppContext.cs is about 78 KB and grows to about
100 KB in draft #99. The risk is semantic drift and duplicated fixes, not
C# itself. Existing optimizations (icon render keys, scratch collection
reuse, lazy history loading, single-flight AULA lifecycle) remain valuable.

## Alternatives considered

| Alternative | Benefits | Risks / decision |
| --- | --- | --- |
| Continue C# and native ports | Lowest short-term migration risk, existing UI/test coverage | Still maintain cross-language protocol parity; acceptable fallback |
| Common Rust library/worker + existing native UI | Reuse common protocol/state and preserve users' working frontends | FFI/IPC, native I/O cancellation and packaging must be qualified; preferred experiment |
| Rewrite full GUI in Rust immediately | Single-language ambition | Regression, accessibility/legacy compatibility, delayed safety fixes; reject for now |
| Tauri GUI | Cross-platform window/menu possibility | System WebView runtime, idle/resource and High Sierra compatibility; optional experiment only |
| egui/native Rust tray | Potential lightweight UI | Native tray semantics and accessibility must be demonstrated; evaluate in S4 |

Rust ownership and typed state can help memory and error handling, but do
not guarantee cancellation of blocking OS calls, memory savings, protocol
correctness, secure updates or successful hardware access. No automatic
adoption based on language preference.

## Proposed component graph

```text
Native tray/dashboard (WinForms | AppKit | Objective-C | PyQt6 / Plasma)
                   | versioned C ABI or authenticated local IPC
CLI + optional read-only API/integrations
                   |
           ajazz-service / ajazz-core
                   |
    device registry / scheduler / observations / alerts / history
                   |
            ajazz-protocol + device profiles
                   |
         platform transport adapters (HID | BLE | OS events)
                   |
                  device
```

Proposed workspace (names and split may be refined after PoC):

| Crate/component | Responsibility |
| --- | --- |
| ajazz-protocol | No OS I/O. Exact report framing, validated decoding and command encoding; fixture/replay/fuzz tests. |
| ajazz-hid | Native adapters and typed errors; preserve interface/usage, actual byte count, report number normalization, same-handle lock and endpoint validation. Candidate hidapi or native FFI, not assumed interchangeable. |
| ajazz-bluetooth | OS battery APIs (BlueZ D-Bus, Windows BLE, macOS CoreBluetooth/OS facilities where supported); opt-in and stable local identity. |
| ajazz-devices | Registry of evidence-backed model/transport profiles, capabilities, per-instance local identity and user aliases. |
| ajazz-core | Observation model, monotonic scheduling, freshness, independent alerts, transport arbitration and policy; no UI toolkit. |
| ajazz-history | Versioned bounded history, migration, atomic/single-writer state and analytics; keep interoperable CSV first. |
| ajazz-service | Single user-session hardware owner and supervised worker isolation, optional local IPC, orderly shutdown. No always-on elevated service. |
| ajazz-cli | list/battery/diagnose/replay with --help, stable exit codes, human output and optional versioned JSON; no independent HID owner when service is active. |
| ajazz-updater | Future isolated/reviewed trusted update engine; separate from runtime and not linked into early PoC. |
| ajazz-ffi | Optional minimal ABI for existing frontends; version/size checked structures or bounded serialized messages and explicit buffer ownership; no Rust panic across ABI. |

Keep existing directory layout and code while experimental crates live in
an isolated workspace/branch. Do not move files merely to match this
proposal. Separate pure decoder from unsafe OS FFI; keep unsafe scoped,
document invariants, review each use. Pin dependencies with Cargo.lock,
review transitive licenses and platform deployment targets; minimize
runtime dependencies.

## Observation contract

A versioned, serializable, read-only model should distinguish:

- Local instance key (opaque for external consumers), detected model or
  unknown, user alias, transport and capability set. Model number is not
  physical identity; do not infer stable identity solely from VID/PID or
  USB path; never export raw serial/MAC/instance path.
- Presence: Present, Absent, Unknown; operation outcomes: OK, Busy,
  AccessDenied, Timeout, Unsupported, Malformed, TransportError, Cancelled.
- Battery state: Fresh (validated value plus measurement UTC and monotonic
  age), Cached (previous valid observation plus age and reason), Sleeping
  (may carry cached display only), Unknown (no invented percentage),
  Disconnected (confirmed absence). User-initiated vs automatic source and
  charging status recorded separately where verified. Do not conflate
  USB discovery failure with disconnection or physically zero charge.
- Only fresh validated samples trigger low battery alerts, history/discharge
  analytics, or external current-state telemetry. Report cached number as
  explicitly cached/aged, not current. Disconnect alert requires confirmed
  missing device and policy debounce. Invalidate cache on identity change,
  ambiguous presence, confirmed removal or expired session.
- Clock uses monotonic deadlines for retries and freshness; wall UTC for
  export/timestamps; actual local time for explicit RTC sync. Sleep/resume
  and wall-clock/DST changes must not cause bursts or false fresh values.

## Profile format / hardware boundary

A typed versioned profile describes model evidence, supported firmware/
revision ranges, VID/PID/usage/interface constraints, transport(s), report
framing and parser selection, read capabilities, approved command constructors,
recovery path and required test fixture IDs. Model IDs 0x06DB (AJ159) and
0x073C (AJ179) are reported by #403; verify the captured reply and context
rather than claiming universal applicability. Shared dock 3151:5007 is
not specific to one mouse. AULA receiver IDs also overlap other models.

The discovery layer validates the opened endpoint, not just path metadata.
Use a typed allowlist and reject any unexpected report framing/length or
unsupported/ambiguous target. No arbitrary raw command UI, generic write
escape hatch, firmware upgrades or bootloader access. Keep raw capture
explicit/consented/local; sanitize fixture provenance and do not store private
identity or upload telemetry. Approved model-specific configuration should
be reversible with explicit apply and readback; it is not part of the initial
read-only PoC. RTC synchronization is itself a hardware write, even when
documented, and requires separate scope and tests.

## Concurrency, persistence and UI

- One owner for each physical device/transport, bounded queue and per-device
  transaction guard, one active operation per device. Multi-client UI/CLI
  reads snapshots/events without competing for hardware. Linux flock is
  advisory: only cooperating applications participate; do not claim vendor
  software exclusion or use a second unlocked descriptor for I/O.
- Blocking feature reports can need a killable supervised process; do not
  confuse an async/thread timeout with cancelling native I/O. Reap or safely
  close the old worker before scheduling new I/O; discard stale generation
  results. A hung device must not stop polling others.
- Use monotonic completion-based scheduling with bounded backoff and jitter
  if justified, distinct discovery & sample schedules, event coalescing and
  independent RTC deadlines per dock. Honor manual refresh/opt-out.
- Prefer direct BlueZ D-Bus subscriptions/events instead of spawning multiple
  busctl processes per round where supported; preserve fallback and correct
  unsupported/unknown semantics. No automatic scan/write or excessive wakeups.
- Keep versioned UTC records, single writer, bounded append/prune, safe temp
  creation and replace, crash/partial-tail recoverability; no simultaneous
  daemon/tray writes. Preserve user CSV history and settings through migration
  with dry-run, backup and explicit recovery; evaluate SQLite only if measured
  workload justifies its extra dependency.
- Use native GUI event loop for presentation only. Cache render/tooltip keys,
  update on change, release GDI/ObjC/Qt resources. Load/downsample graph
  history outside UI, with cancellation on range/device change.
- Optional local IPC/API uses bounded framed messages, least privilege, local
  user/peer checks and authentication as applicable (Unix domain socket and
  Windows named pipe candidates). No arbitrary remote control; local REST
  remains explicit/read-only and loopback-bound. No raw HID through API.

## Compatibility and references

- `hidapi` candidate API:
  https://docs.rs/hidapi/latest/hidapi/struct.HidDevice.html .
  Feature reports are distinct from Input Reports; read_timeout is not
  a guaranteed Feature Report cancellation primitive.
- macOS Rust compilation targets:
  https://doc.rust-lang.org/rustc/platform-support/apple-darwin.html .
  The compiler target OS floor alone does not prove all dependencies,
  native framework calls or packaging run on the actual Intel 10.13 host.
  Preserve the Objective-C legacy client unless validated on the real target.
- Tauri WebView prerequisites: https://v2.tauri.app/start/prerequisites/ .
  No mandatory WebView for a resident tray without comparative evidence.
- Current [roadmap](ROADMAP.md), [resource comparison](RESOURCE_OPTIMIZATION.md),
  [hardware matrix](VALIDATION_MATRIX.md), [local API](LOCAL_API.md),
  [HA bridge](HA_BRIDGE.md), [future development backlog](NEXT_DEVELOPMENT_PLAN.md).

## Go/no-go and rollback

Implement parser/fixtures and read-only CLI first in an isolated PR. Compare
the actual native transports and signed-off behavior. Move common state only
after equivalence, then add optional ABI/IPC and UI integration. Retain native
build + previous storage/installer paths and feature flag. A candidate must
fall back to a previous working native mode or version without losing saved
history/settings; never run both hardware owners simultaneously. If safety,
legacy compatibility, resource or maintenance goals fail, retain the existing
clients and shared fixtures rather than force migration.
