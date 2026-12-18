# Rust experiment and Peripheral Manager qualification

Status: PROPOSED / NOT RUN. 2026-12-18.
This is a test and measurement plan, not evidence of completed tests,
hardware support or measured Rust improvements.

## Required evidence

For each candidate record exact source SHA/tree, artifact SHA-256, toolchain
and dependency identity, target OS/arch, profile/transport and fixture version,
commands, exit code, timestamps and PASS / FAIL / SKIP / NOT_RUN / BLOCKED
summary. Keep raw data local; publish only sanitized fixtures/measurements.
A simulator or offline replay pass is not a hardware pass. CI success is not
release admission. Existing [hardware acceptance](HARDWARE_ACCEPTANCE.md),
[validation matrix](VALIDATION_MATRIX.md) and [resource measurement](RESOURCE_OPTIMIZATION.md)
remain applicable. Separate actual hardware gates on issues #34, #53 and #93.

## Test matrix

| ID | Area | Required test scenarios |
| --- | --- | --- |
| Q01 | Protocol replay | Same versioned corpus on C#, Swift/ObjC shared decoder, Python and Rust; numbered 05, unnumbered/stripped 00 and legacy compact replies, valid 1–100 HID vs valid BLE 0–100, malformed lengths, status bits, keyboard slot, zero/unknown, RF boot, sleep; model/transport context and real vs synthetic tagged. |
| Q02 | Parser robustness | Rust property/fuzz tests with arbitrary lengths and bytes, no panics/unchecked indices or acceptance of malformed recognized full-status frames; explicit unknown reasons. |
| Q03 | Identity | AJ159/AJ179 shared VID/PID with differing model answer, two equal models, moved USB port, hidrawN reuse, duplicate alias, AULA shared IDs, reopen/replug, BLE/USB handover; no false identity merges. |
| Q04 | HID access | Exact target interface, usage, report framing and verified allowlist; blocked nonapproved write, unknown model, wrong target, changed path, unplug or access denied. Run read-only by default; no speculative commands. |
| Q05 | Scheduling | Many devices; same-device single flight, distinct device independence, deadline/backoff, forced refresh, manual vs auto, generation invalidation, sleep/resume and clock changes, multiple docks, opt-out/stop. |
| Q06 | Hung I/O | Inject hung feature SET/GET/open, native errors, timeout, unplug, late response, worker death and restart, UI close; worker reaped before additional I/O, no endless worker accumulation. |
| Q07 | Presence/alerts | Fresh vs cached vs unknown vs confirmed disconnect, invalid enumeration, hysteresis/muted thresholds, changing settings, no duplicate notification, no cached history/discharge/alerts, reconnect recovery. |
| Q08 | Persistence | Legacy CSV/settings import on disposable data, path move, bounded retention/permissions, malformed/truncated tails, full disk, partial write, concurrent clients, restart backup/restore, no silent history loss. |
| Q09 | Analytics | Synthetic and measured charge/discharge sessions, gaps, noisy percentages, UTC/DST, confidence/observation age, unknown charging status, no invented health/remaining capacity. |
| Q10 | Platform UI | Windows 10/11 x64 Explorer restart/tray overflow/DPI 125–200%, modern macOS Intel+Apple Silicon status menu and notifications, physical Intel 10.13 menu bar, Linux KDE/GNOME tray support/fallback; EN/RU/UA, light/dark/high contrast and keyboard/accessibility checks. |
| Q11 | Updater | Authenticated manifests and correct channel/version/platform; wrong signer/key, corruption, downgrade, replay, size/redirect, permission and duplicate update refusal; Windows staged file swap/start/timeout, Linux privileged path and transaction regression, macOS bundle swap; crash/power-loss simulation at every step, known-good rollback and ready handshake. |
| Q12 | Packaging | Existing portable and installer, native upgrade/uninstall preserving data, macOS universal and separate High Sierra, DEB/AUR/Flatpak/CLI; packaged executable and actual targets, distro permissions and no elevation by default. |
| Q13 | Local API/HA/MQTT | Explicit enable, loopback/auth checks, deny unauthorized control, schema compatibility, expiry availability, optional remote TLS verification, no leakage of internal IDs/secrets, no duplicate polling, off by default. |
| Q14 | Mouse, dock, keyboard writes | Separate explicit hardware scope only. Capture original setting, supported identity, exact approved command and bounds, explicit apply, readback, rollback and restoration on fault; no firmware/bootloader. |
| Q15 | Soak and resource budgets | Repeat baseline comparison, 168-hour continuous run including sleep and hotplug, track heap/private bytes/RSS, handles/threads/GDI/USER/wakeups, disk and CPU; resource targets assessed without weakening correctness. |
| Q16 | Release/supply chain | Pin toolchain/actions/dependency lock, Cargo audits/license/SBOM and artifact provenance, signed distribution, exact candidate reproducibility and rollback evidence, explicit owner release approval. |

### Hardware matrix (initial, extend with confirmed profiles)

| Device/transport | Required targets and cases |
| --- | --- |
| AJ179 APEX / compatible 8K dock, cable, BLE | Windows 10/11, Linux and modern macOS where each transport is supported; separate physical High Sierra USB run. Two different owner-confirmed charge levels, awake/sleep/wake/replug, identity, model and optional RTC readback. |
| AJ159 APEX / shared 8K dock, cable, BLE | Same matrix, especially formerly zero/unreadable F7 response (#53). Correct unknown when not verifiable. |
| Two APEX receivers / same or distinct models | Independent samples, poll intervals, tray rows, notifications/history, no mixed replies, no accidental target swap. |
| AULA L99 / verified receiver | Windows opt-in battery read, prolonged sleep/wake, independent state, ambiguity with shared receiver ID, only confirmed transport support. Linux/macOS/other capabilities experimental until tested. |
| No device / unsupported ID / vendor tool running | Accurate absence vs unknown/busy, no arbitrary access, no speculative writes, low background costs, safe recovery when device becomes available. |

Obtain physical results on exact candidate artifact; retain untested
combinations as NOT_RUN/UNSUPPORTED, not PASS. Do not require the user to
own unavailable equipment to mark an unrelated offline test complete.

## Proposed optimization targets (not actual results)

Published v0.4.0-beta.1 file sizes at audit snapshot: Windows portable
179241775 bytes (170.9 MiB), Windows Setup 50197379 bytes (47.9 MiB),
Linux Flatpak 97901088 bytes (93.4 MiB). These are different package
formats and should not be directly compared as executable sizes.

| Metric | Experimental target | Interpretation |
| --- | --- | --- |
| Windows portable package | 5–15 MiB | Stretch goal; same feature/runtime packaging scope, no security/test trade-off |
| Normal resident memory | 10–30 MiB | Total owner/worker + tray processes, specify working set/private bytes/RSS |
| Idle CPU | <0.1% of one logical core | Defined steady state, no devices/window/network optional feature load; also separate normal polling workload |
| Startup | <0.5 s | Define process start to responsive tray and report time to first fresh reading separately |
| Continuous operation | 168 h | No unrecovered hangs/crashes or growth in process/handle/thread/UI object counts |
| Memory growth | <=5 MiB across 168 h | Warmed baseline, compare stable phase, all required processes included |

These are hypotheses for measurement, not guaranteed or mandatory published
claims. Qualification first defines representative workloads/measurement
uncertainty. Retain existing implementation if safety or parity regresses
or benefits do not justify maintenance cost. Do not remove validated device
support or required security controls to meet size targets.

### Benchmark procedure

1. Use identical OS build/architecture, machine, power profile, hardware,
   poll intervals, features and app settings. Record both exact commits and
   packages. Do not run two competing hardware owners.
2. Establish cold start, warm start, idle without devices, normal single/
   multi-device sampling, prolonged sleep, history window/large history,
   BLE, manual refresh, optional integrations off/on as separate workloads.
3. Warm up, run each steady comparison at least three times (longer if
   variance warrants); use existing tools/Measure-TrayResources.ps1 and
   compare_tray_resources.py on Windows, appropriate native OS metrics
   elsewhere. Measure process tree total, CPU time / wall time per logical
   core, median/p95, memory, handles/GDI/USER, threads, wakeups, disk writes
   and package file size (compressed/uncompressed separately).
4. Perform independent 168 h soak; sample trends, errors, missed polls,
   cache age, device recovery and leaks; document downtime and failure.
5. Report actual deltas with raw samples, conditions, uncertainty and
   FAIL/NOT_RUN cases. A smaller executable alone is not proof of less RAM,
   lower CPU, or improved battery measurements.

## CI design (future implementation)

- Offline pure Rust unit/integration tests, common replay across languages,
  `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
  -- -D warnings`, `cargo test --workspace --locked` (adapt feature matrix
  to OS-specific crate availability), bounded fuzz/property tests.
- Native builds on Windows x64, modern macOS Intel/ARM64 and Linux x64;
  High Sierra deployment-target/linkage checks plus real Intel host acceptance.
  Windows ARM64/Linux ARM64 only after build and native/physical qualification.
- Pin actions/toolchains/dependencies, stable exit codes, JUnit/structured
  artifacts, explicit timeout and reproducibility checks, dependency audit,
  license/SBOM and release candidate provenance. No secrets/unsanitized HID
  evidence in artifacts. Do not replace a missing historical artifact with
  unrelated bytes or silently rerun a publication workflow.
- Subdivide CI into fast offline gates and native/physical integration gates;
  branch review on exact source head, separate publisher approval and
  authenticated package verification.
- The initial PoC PR must not change existing CI requirements or production
  release workflow behavior. Add only narrow PoC checks later via review.

## Stage sign-off

S0: exact combined branch regression, unresolved P0 blockers closed, no
duplicate updater logic, existing code still releasable under prior rules.
S1: Q01–Q04 offline plus bounded targeted read-only hardware acceptance.
S2: Q03–Q09 and worker/service lifecycle.
S3: Q10/Q12/Q13 parity and fallback/upgrade/migration.
S4: Q15 side-by-side results and maintenance/legacy compatibility decision.
S5: supported profile Q14 plus Q11/Q16, full native/hardware gates and explicit
release authorization. Track every unmet criterion rather than marking it
complete on planning approval.
