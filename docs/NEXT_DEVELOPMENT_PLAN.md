# Next development plan — Peripheral Manager

Status: PROPOSED / planning only, 2026-12-18.
Owner requested recording the architecture, optimization, and feature proposals
for future implementation. This document does not authorize a release, merge,
hardware write, or API exposure. Versions are illustrative milestones; existing
roadmap commitments remain in force.

## 1. Verified starting point (snapshot)

- Default branch: `main` at `95cdf35ad9e18a814c9ee9d24378232bbf51ba8e`
  (0.3.0-beta.60).
- Published [v0.4.0-beta.1](https://github.com/iSentinel/AJAZZ-Battery-Tray/releases/tag/v0.4.0-beta.1)
  and separate Intel [v0.4.0-highsierra.1](https://github.com/iSentinel/AJAZZ-Battery-Tray/releases/tag/v0.4.0-highsierra.1)
  point to `a2022ed8e8e92259a1f90479b2fdc8a09ccc64ad`, not the current main.
  The beta release is marked non-prerelease in GitHub; treat explicit tag/channel
  semantics separately from the GitHub prerelease flag.
- Windows C#/.NET 8/WinForms; modern macOS Swift/AppKit; legacy Intel macOS
  High Sierra Objective-C/AppKit; Linux Python/PyQt6/CLI/Plasma in #402.
  Preserve existing delivery paths and the separate legacy macOS edition.
- Open PR snapshot (prior review, refreshed head identities on 2026-12-18):

| PR | Reviewed head | CI workflows at audit snapshot | Integration status |
| --- | --- | --- | --- |
| [#402](https://github.com/iSentinel/AJAZZ-Battery-Tray/pull/402) | 392e38af9be5e4cbec62c7cd11f3d97e52a10bbe | 4/4 success | Linux baseline and F7 findings; physical Windows/Apple and packaging acceptance separate |
| [#403](https://github.com/iSentinel/AJAZZ-Battery-Tray/pull/403) | e531cad84770a3b7a2701f48640fc33c3a21c043 | 3/3 success | AJ179/AJ159 identity and readback evidence; stacked on older #402 base |
| [#404](https://github.com/iSentinel/AJAZZ-Battery-Tray/pull/404) | 241dd0fb637742f08a65d7a34699d2e8916ef9eb | 4/4 success | All-platform updater; unresolved security/rollback findings; stacked on older #402 base |
| [#405](https://github.com/iSentinel/AJAZZ-Battery-Tray/pull/405) | c202cde56b27d00781f4e78ed46493f54357565f | 3/3 success | Windows/macOS alternative to #404; unresolved shared updater findings |
| [#99](https://github.com/iSentinel/AJAZZ-Battery-Tray/pull/99) | 4e94b93ea1aa95bc61ba40b22457ad4ac9feafb9 | 16/19 success | Draft, 440 files, 53,579 insertions and 1,453 deletions; three failed evidence workflows |

These 30/33 successful runs are historical snapshot evidence, not a new
test run or release authorization. Recheck all heads and checks before
integration. An approval on an earlier commit is not acceptance of a new one.

## 2. Guiding decisions

1. Stabilize and integrate the existing implementations before switching
   production defaults. Maintain existing C#, Swift, Objective-C, and Python
   clients throughout the experiment.
2. Investigate Rust as an incremental common-core replacement rather than
   rewrite the whole product. See [Rust core architecture](RUST_CORE_ARCHITECTURE.md).
3. Keep the tray fast, local-first, unelevated and independent of vendor
   software. Optional network integrations and GUI windows must not add
   background polling or mandatory dependencies when disabled.
4. Prefer one hardware owner per device/transport, one versioned observation
   and capability schema, and one shared protocol corpus. Platform-native
   transports and UI remain separate.
5. Preserve [existing hardware safety and release rules](ROADMAP.md), including
   per-device authorization/evidence for writes, explicit apply, readback,
   rollback and privacy. No firmware/bootloader work or generic raw writes.
6. Adopt [measurable validation gates](RUST_QUALIFICATION_PLAN.md). No optimization
   claim until comparable measurements exist; do not infer physical support from CI.
7. Keep the .NET support/security migration ([#144](https://github.com/iSentinel/AJAZZ-Battery-Tray/issues/144))
   and toolchain inventory ([#142](https://github.com/iSentinel/AJAZZ-Battery-Tray/issues/142))
   active while Windows C# remains supported; Rust is not a shortcut around them.

## 3. Delivery sequence

| Stage | Proposed milestone | Scope and exit gate |
| --- | --- | --- |
| S0 | 0.4.x | Integrate #402/#403 on the latest compatible base; reconcile #99; resolve updater blockers and select one updater implementation; independent native builds and owner hardware acceptance. |
| S1 | 0.5.0-dev | Experimental `feature/rust-core`, common parser, typed HID transport, read-only CLI and sanitized cross-platform replay. Existing defaults unchanged. |
| S2 | 0.5.x | Common device identity, states, per-device scheduler, history, alerts, capabilities, isolated worker, optional local IPC. |
| S3 | 0.6.x | Integrate existing OS-native UI via a bounded versioned ABI or IPC; feature flag and tested rollback. |
| S4 | 0.7.x | Evaluate a lightweight native Rust tray against existing UI; decide go/no-go using performance, parity, accessibility, and legacy support evidence. |
| S5 | 1.0.0 | Peripheral Manager feature parity and verified device profiles, packaging, optional integrations, real hardware and release admission. |

Stages are dependency gates, not promised release dates. Independent work
can proceed in parallel when it cannot affect production or hardware safety.
Keep [RESUME.md](../RESUME.md) and this backlog updated at each implementation
checkpoint; use small, reviewable PRs. Do not start a production migration
while unresolved P0 safety or release blockers remain.

## 4. Prioritized implementation backlog

IDs are stable planning identifiers, not GitHub issue or PR numbers.
All rows are OPEN / PLANNED unless explicitly described as existing partial
work. Reuse existing reviewed code; link and close rather than duplicate
work already completed on a verified integrated head.

| ID | Priority | Work item / rationale | Acceptance |
| --- | --- | --- | --- |
| INT-01 | P0 | Integrate #402, then rebase/review #403 against the actual integrated Linux tree. #403 and #404 currently target older #402 head 969efec604c5bc9effe0d00da2e69e437ff4a097. | Re-run Windows/macOS/High Sierra/Linux and offline replay against resulting merge tree; preserve #402 lock/history fixes and #403 model identity evidence. |
| INT-02 | P0 | Triage draft #99 into reviewable slices; compare overlapping BatteryReportParser.cs, AjazzHidReader.cs, macOS/High Sierra sources, release workflow, tests, validation docs. | Deduplicate or reconcile each slice with #402/#403; retain native worker and fixture improvements; regenerate unavailable artifact evidence, no large unreviewed merge. |
| INT-03 | P0 | Reconcile #404/#405 updater implementations; do not merge overlapping Windows/macOS changes twice; investigate three #99 failed runs (47525521481, 47525521705, 47525521471). | Single chosen updater design, current CI, fresh candidate-bound evidence (rather than trusting expired old artifacts). |
| PROTO-01 | P0 | Normalize platform report framing and F7 status semantics. Compare current C#/Swift/ObjC and Linux implementation, #99 shared decoder and #402/#403 physical evidence. | Identical expected outcomes across physical/synthetic corpus; distinguish fresh, stale, malformed, sleep, unknown, presence, transport; no false battery display. |
| PROTO-02 | P0 | Maintain exact model/transport capability and command allowlists. | VID/PID/revision/usage/interface and model checks; reject ambiguous/unknown layouts before I/O; explicit readback and safety review for writes. Preserve #403 verified model identifiers; do not equate model ID with physical instance. |
| IO-01 | P0 | Isolate potentially uninterruptible HID calls. Existing main OnPollTimer/Task.Run and Swift synchronous IOKit calls cannot guarantee cancellation. Reuse relevant #99 worker isolation. | Finite deadline, cancel or reap worker before new I/O; late responses discarded, shutdown and unplug handled; unrelated devices remain responsive. See #93. |
| IO-02 | P1 | One hardware owner for Linux daemon/tray/CLI, and analogous single-owner contract on all OS. Retain #402 same-FD flock checks where applicable. | No duplicate polling or writes; two clients and two devices, hotplug, crash recovery and advisory-lock limitations validated. |
| IO-03 | P1 | Independent monotonic per-device deadlines, bounded queues, adaptive idle/sleep backoff, refresh-on-demand, coalesced hotplug events. | No catch-up bursts, no duplicate simultaneous polls, bounded time to fresh reading, stop on opt-out; plan clock sync independently and per dock. |
| ID-01 | P1 | Stable local instance ID, model vs transport vs alias separation; replace direct hidrawN labels / Windows path hash dependencies where evidence permits. | Replug, port move, controller/dock change, dual identical mice, USB/BLE handover; preserve or explicitly remap aliases/history, no silent merging. |
| DATA-01 | P1 | Versioned common observations and settings; single writer, interrupted-write recovery, bounded retention, time zone/UTC, backup/restore. | Existing Windows/macOS/Linux histories migrate read-only first, no overwrite/loss; bounded CSV remains default until storage measurements justify alternative; no extra DB runtime requirement by default. |
| DATA-02 | P1 | Battery analytics: charge/discharge sessions, verified charging/end of charge, estimate remaining time with observation count, confidence and last fresh time; CSV import/export. | Fresh valid observations only, invalid/cached/gapped sessions excluded; no battery-health/capacity claims from percentage alone. |
| UI-01 | P1 | Refactor large Windows TrayAppContext into view, monitoring, notifications/history/settings and platform adapters; move blocking history reads off UI. | Existing UI and preferences maintained; no redraw/menu churn for unchanged state; chart load/refresh and cancellation verified. |
| UI-02 | P1 | Consistent Device Manager: multiple rows, model/alias, live/cached/unknown badge, source, age, status reason, tray visibility and color, intervals/alerts, history, diagnostics. | High DPI/theme/keyboard accessibility and EN/RU/UA checks; explicitly choose action target, no implicit writes. macOS parity separately validated. |
| UI-03 | P2 | Evaluate native Rust tray and optional settings window. Tauri/egui optional experiments, no mandatory WebView in normal tray. | Native tray behavior, icon pinning/Explorer restart, macOS menu bar, Linux StatusNotifier/desktop compatibility, no loss of existing features; measured resource gains. |
| UPD-01 | P0 | Publisher-authenticated signed manifest with pinned trust/key rotation, version+channel+platform binding and anti-rollback; SHA-256 is integrity, not independent publisher authentication. | Wrong/missing signature, key, tag, platform, channel, stale/downgrade, oversize, malformed metadata and redirect rejection; update opt-out respected; release remains held until trust/qualification. |
| UPD-02 | P0 | Windows portable helper must bind the verified staged file/hash/signer to the transaction immediately before atomic replace; process identity, lock, timeout and rollback. | Fault injection at every step including failed Process.Start, stale PID, timeout, duplicate start/update, locked file, crash/power-loss simulation, wrong .new payload; never commit until authenticated new candidate performs real health handshake. |
| UPD-03 | P0 | Linux privileged copy must not check pathname then reopen; same safe fd with bounded read, verify signed root-owned staging, serialized version/install transaction. Use distro/package manager path where possible. | Refuse symlink/replaced/FIFO/nonregular/oversize files, downgrade and parallel installs; test native package version ordering and trusted repo/packager mechanism. |
| UPD-04 | P1 | macOS helper: authenticated bundle identity, signed payload, durable pending/backup state, rollback/relaunch; avoid process name only health test. | Interrupted bundle swap, bad code signature, start failure, hung startup, permission errors and version regression; separate High Sierra update policy. |
| DEV-01 | P1 | AJ159/AJ179 read-only status/model/revision/actual firmware, DPI stages, polling rate, supported capabilities. Preserve #403 readback evidence. | Compare same awake/sleep/replug device with manufacturer tool when available; no automatic write, unsupported fields unknown. See #53/#34. |
| DEV-02 | P2 | Explicit mouse configuration: DPI, polling rate and local profiles; existing roadmap's sleep, debounce, LOD, motion sync, button/RGB/macros only after per-model evidence. | Read-before/apply/read-back, original settings backup, rollback, model-specific whitelist; no firmware updates or bootloader. |
| DOCK-01 | P2 | Dock Manager: independent RTC/clock/calendar, verified charge/status, brightness and configurable screens, CPU/GPU telemetry, selected GPU and optional supported media. | Confirm individual dock and display protocol, size/rate and restoration to clock; opt-in, no speculative writes or persistent traffic. |
| KEY-01 | P1 | AULA L99 independent monitoring/profile and physical identity clarification. | Known vs stale charge, sleep/wake, BLE/USB/2.4 GHz, low-battery and dual-device regression; see AULA_SLEEP_ACCEPTANCE.md. |
| KEY-02 | P2 | L99 optional telemetry/RTC/weather/display/other settings, only where keyboard and transport evidence permits. | Verified vendor payload and screen result before enabling each feature; readback/recovery; unsupported metrics unknown. |
| INTG-01 | P2 | Optional local read-only API, MQTT/Home Assistant and Prometheus metrics exporter (independent optional component). | Local/disabled default; explicit consent, auth, no secrets in logs, TLS verification for remote broker, defined unavailable/expiry, no duplicate polling; reuse existing LOCAL_API/HA_BRIDGE designs. |
| PERF-01 | P1 | Resource benchmark baseline: CPU, RSS/private bytes, handles, GDI/USER, threads, wakeups, disk, package sizes, startup, 168 h soak. | Same machine/configuration, repeated runs and raw samples, label target vs measured; optimization must not alter HID semantics. |
| CI-01 | P1 | Shared replay and native cross-platform CI, pinned dependencies/toolchain, reproducibility, SBOM/license/advisory evidence, fuzz/property/fault tests. | Pass required matrix on exact HEAD; track skip/unsupported honestly, independent physical matrix and release gate, reuse #99 qualification tooling. |
| PKG-01 | P2 | Preserve portable/installer, universal and Intel legacy Apple package, Linux Debian/AUR/Flatpak/CLI; evaluate Windows ARM64 and Linux ARM64. | Native package install/upgrade/uninstall, permissions and runner/real-target evidence per variant, no unsupported compatibility claims. |

## 5. Feature roadmap / UI contract

The application remains a lightweight tray-first manager, not a full vendor
utility clone. Proposed dashboard structure:
- device list (one row per physical instance): icon, known model and local
  alias, current transport, battery/freshness, last observation time, status;
- selected device: supported capabilities, polling/alerts/colors, history and
  diagnostics; configuration controls only if explicitly verified and enabled;
- optional mouse, dock, keyboard panels gated by each profile capability;
- global settings, localization, startup, backup/export, release channel;
- optional integration settings separate from the foreground monitor.

Do not represent demo percentages as measured values. All views consume the
same typed snapshot. Actions must select a specific instance, report outcomes
and avoid hidden configuration changes. Support screen-reader/keyboard access,
scaling, dark/light/high-contrast and long localized labels.

## 6. Next actionable engineering task

Complete S0 integration review, then create a bounded read-only Rust PoC PR.
First deliverable: repository-backed fixtures with provenance and a decoder
whose result matches the accepted existing implementation. Add a CLI
`list`, `battery`, `diagnose --offline`, and `replay` interface only after
coverage is proven. Add explicitly invoked dock RTC synchronization as a
separate reviewed scope after the read-only PoC and physical verification;
it is a write and is not authorized by this planning document.

No code migration, changed CI defaults, package publication, firmware
operation, or direct main changes are performed by this plan.
