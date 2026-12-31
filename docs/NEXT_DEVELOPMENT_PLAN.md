# Next development plan — Peripheral Manager

Status: IN PROGRESS. Written on 2026-12-18, state updated on 2026-12-31.
This document does not authorize a release, merge, hardware write, or API
exposure. Versions are illustrative milestones; existing roadmap commitments
remain in force. Progress is tracked in
[#407](https://github.com/iSentinel/AJAZZ-Battery-Tray/issues/407).

## 1. Where the project stands (2026-12-31)

- Published versions are still
  [v0.4.0-beta.1](https://github.com/iSentinel/AJAZZ-Battery-Tray/releases/tag/v0.4.0-beta.1)
  and, for macOS 10.13,
  [v0.4.0-highsierra.1](https://github.com/iSentinel/AJAZZ-Battery-Tray/releases/tag/v0.4.0-highsierra.1),
  both of 2026-12-14. Nothing below is published yet.
- Released apps: Windows C#/WinForms (.NET 11 in `main`), macOS Swift,
  High Sierra Objective-C. Linux Python tool and tray are in `main`.
- Rust: shared core, `ajazz` command line tool and a tray program for
  Windows, macOS and Linux are in `main` as an experiment. The Windows setup
  program replaces the regular app
  ([#460](https://github.com/iSentinel/AJAZZ-Battery-Tray/pull/460),
  [#466](https://github.com/iSentinel/AJAZZ-Battery-Tray/pull/466)). It was
  tried on a build machine only, not on the owner's computer.
- Stage S3 (connect the core to the old apps) is dropped for Windows and
  High Sierra, because the Rust program takes the place of those apps. For
  the macOS Swift app and the Linux Python app nothing is decided yet.
- [#99](https://github.com/iSentinel/AJAZZ-Battery-Tray/pull/99) and
  [#411](https://github.com/iSentinel/AJAZZ-Battery-Tray/pull/411) were closed
  without merging; their branches are kept.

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
7. The .NET support/security migration ([#144](https://github.com/iSentinel/AJAZZ-Battery-Tray/issues/144))
   is done. Keep the toolchain inventory ([#142](https://github.com/iSentinel/AJAZZ-Battery-Tray/issues/142))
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
The table keeps the plan as written on 2026-12-18; the state of each row is in
[section 7](#7-state-of-the-backlog-2026-12-31).
Reuse existing reviewed code; link and close rather than duplicate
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

## 6. Next steps

1. Rust tray: High Sierra app bundle
   ([#471](https://github.com/iSentinel/AJAZZ-Battery-Tray/pull/471)), then
   take over the settings and history of the regular app, then Windows
   notifications under the name of the program.
2. Owner checks on real devices: the Windows setup program, the blue and the
   orange AJ159 ([#53](https://github.com/iSentinel/AJAZZ-Battery-Tray/issues/53)),
   the AJ179 between USB and Bluetooth
   ([#34](https://github.com/iSentinel/AJAZZ-Battery-Tray/issues/34)).
3. Before the next release: list of third-party components and licences
   ([#142](https://github.com/iSentinel/AJAZZ-Battery-Tray/issues/142)).
4. After the move to Rust: the ideas in
   [#470](https://github.com/iSentinel/AJAZZ-Battery-Tray/issues/470).

A release is published only when the owner asks for it.

## 7. State of the backlog (2026-12-31)

DONE: merged and covered by automatic tests. PARTLY: some of the row is merged.
OPEN: not started. DROPPED: not needed any more. DONE does not mean checked on
real devices; that is in the [validation matrix](VALIDATION_MATRIX.md).

| ID | State | What is there, what is missing |
| --- | --- | --- |
| INT-01 | DONE | #402 and #403 merged. |
| INT-02 | DROPPED | #99 closed without merging. .NET 11 (#461) and the separate process for the full HID report (#463) were written anew. |
| INT-03 | DONE | #405 merged for Windows and macOS, #404 closed. |
| PROTO-01 | DONE | Shared replies in `protocol/fixtures` (#408, #409), replayed by the Rust, C# and Linux tests. |
| PROTO-02 | PARTLY | Rust checks the interface and the exact request before sending (#412, #414, #422). The older apps keep their own lists. |
| IO-01 | PARTLY | Windows: time limit for the full report (#463 to #465). Rust: a blocked device is reported (#448), but the reading is not stopped. |
| IO-02 | PARTLY | Windows: one lock for all copies of the app (#463). Rust: one copy per user (#449), but no lock shared with the regular app. Linux: file lock. |
| IO-03 | PARTLY | Own reading interval per device (#439). Waiting longer while a mouse sleeps is missing. |
| ID-01 | PARTLY | Devices are told apart while the program runs (#415). Two equal docks can still swap names after a restart. |
| DATA-01 | PARTLY | Rust settings are saved in one step, with a copy and restore (#416, #438). Taking over the settings of the regular app is in progress. |
| DATA-02 | PARTLY | History, hours left and chart (#426, #430, #447). Charging sessions and CSV import are missing. |
| UI-01 | OPEN | Useful only if the C# app stays; decide after the move to Rust. |
| UI-02 | PARTLY | Program window with choices per device (#455 to #459). Scaling, contrast and keyboard use are not checked. |
| UI-03 | DONE | Rust tray and window for Windows, macOS and Linux. |
| UPD-01 | PARTLY | macOS checks a publisher signature of the checksum file. Windows checks SHA-256 only. |
| UPD-02 | PARTLY | Portable Windows copy: the file is checked again before the swap, old copy comes back when the start fails (#405). No publisher signature. |
| UPD-03 | OPEN | Linux has no automatic update; #411 was closed. |
| UPD-04 | PARTLY | macOS: signature and bundle checks, health check and return to the old copy (#405). High Sierra has no automatic update. |
| DEV-01 | PARTLY | Mouse model on Windows, Linux and in Rust (#403, #452). DPI, polling rate and firmware are read on Linux only. |
| DEV-02 | PARTLY | Linux tool sets DPI and polling rate and reads them back. No profiles, nothing in the other apps. |
| DOCK-01 | PARTLY | Clock, charge and a panel with date and load on the dock screen (#423, #424, #454). Brightness and pictures are missing. |
| KEY-01 | PARTLY | AULA L99 charge on Windows, in Rust (#414) and on Linux (#469). Sleep and wake are not checked. |
| KEY-02 | OPEN | Needs a recording of the original program first. |
| INTG-01 | PARTLY | Local read-only API in the Windows app and in Rust (#435), Home Assistant preview. No Prometheus. |
| PERF-01 | PARTLY | First four-minute measurements, see [rust/README.md](../rust/README.md) (#462). The 168-hour run and measurements with devices are missing. |
| CI-01 | PARTLY | Fixed Rust version and dependencies, tests on three systems, random replies for the Rust decoder. Licence list and security advisory check are missing (#142). |
| PKG-01 | PARTLY | Rust setup program for Windows (#460, #466, #467) and Linux packages for the Python tool. Rust app for macOS is in #471. |
