# Resume — Rust tray: program icon

- Owner result (Windows, 2026-12-23, build of PR 416): saved settings
  survive a restart and the "Receiver disconnected" notification
  arrives after the dock is unplugged. Low battery toasts: not seen yet.
- ajazz-tray.exe now carries an icon and a description (build.rs +
  winresource; icon drawn by assets/make_icon.py). CI checks that the
  resource is in the Windows file. macOS has no bundle, so no icon there.

# Resume — Rust tray builds for macOS (menu bar), aimed at High Sierra

- ajazz-tray shell now compiles for Windows and macOS. System-specific
  code is in src/shell/system_windows.rs and system_macos.rs (same
  functions: prepare, settings_folder, notify, starts_at_sign_in).
- macOS: menu bar icon, tooltip, menu, settings file, languages. No
  notifications and no start at sign-in yet (both need an app bundle).
- CI builds ajazz-tray on macos-15-intel with deployment target 10.13
  and checks the minimum version with otool, as for `ajazz`.
- NOT_RUN on any Mac. Unknown: whether tao / tray-icon / objc2 start on
  10.13 at all (they may call newer AppKit methods at run time). The
  owner's High Sierra Mac is the only real test.

# Resume — Rust tray: languages and start with Windows

- ajazz-tray `texts`: every shown text in EN / RU / UK. Language follows
  Windows (sys-locale) unless chosen in the new Language menu; saved as
  `language=auto|en|ru|uk`. Device names and error details stay English.
- ajazz-tray `startup` + shell: "Start with Windows" writes the HKCU Run
  value `AJAZZBatteryTrayRust` (winreg). The C# app uses another value
  name, so they do not collide.
- Shell split into src/shell/{mod,worker,menu,system}.rs.
- NOT_RUN on a real desktop for this slice. Next: tray for High Sierra.

# Resume — Rust tray: notifications and saved settings

- Owner result (Windows, 2026-12-23, build of PR 415): the Rust tray
  "shows everything, both the mouse and the keyboard". First real
  desktop run of ajazz-tray. High Sierra: nothing yet.
- ajazz-tray `notice`: low battery / receiver disconnected events become
  Windows toasts (tauri-winrt-notification, sent under the PowerShell
  app identity because there is no installer).
- ajazz-tray `settings`: AULA switch and interval (15/30/60/120 s) are
  kept in %APPDATA%\ajazz-tray\settings.txt; a damaged file gives safe
  defaults. Menu has interval choices.
- NOT_RUN: toasts and the settings file were only compiled and unit
  tested. Next: autostart, RU texts, alert level choice, then a tray for
  High Sierra.

# Resume — experimental Rust tray for Windows (ajazz-tray)

- Owner asked to continue with the Rust version of the app itself; the
  coordinator picked the trial tray (plan item UI-03 / stage S4, started
  early as an isolated experiment). Existing apps are unchanged.
- New crate ajazz-service: `Service::poll` (moved out of `ajazz watch`)
  polls all APEX battery interfaces and keeps one Monitor per device.
- New crate ajazz-tray: `view` (texts, badge = lowest fresh value, else
  lowest cached) and `icon` (32x32 picture with the number, drawn in
  memory) are plain rules with tests. `src/shell.rs` is the Windows part
  (tray-icon + tao): worker thread polls every 30 s, main thread redraws
  only on change. Menu: device lines, AULA L99 switch (off at start),
  Refresh now, Quit.
- Hardware result (owner, Windows, 2026-12-23, build of PR 414):
  `ajazz battery --aula-l99 --verbose` read the L99 at 57%
  (`20 01 00 39 ... 5A`) and AJ179 through the dock at 100% in one run.
- Not done yet: low battery notifications, saved settings (interval,
  alert levels, AULA switch), autostart, single-instance guard, RU/UA.
- NOT_RUN: the tray was only compiled (Linux cross build + Windows CI);
  nobody has seen it on a real desktop yet. About 90 extra crates come
  with tray-icon and tao on Windows; weigh this in the S4 decision.

# Resume — AULA L99 battery read in Rust (opt-in)

- First hardware result (owner, Windows, 2026-12-23): `ajazz battery
  --verbose` read AJ179 through dock 3151:5007 at the first step:
  `05 00 00 64 01 00 01 02` = 100% (F7 status). High Sierra: NOT_RUN.
- Owner's `list --all` shows the L99 dongle 05AC:024F with FF60:0061 on
  interfaces 3 and 4; only interface 3 is the known battery interface.
- ajazz-hid::aula_l99: writes the one approved query as an output
  report, reads up to 3 input reports (300 ms each), skips other
  traffic. `ajazz battery --aula-l99` uses it; without the option the
  dongle is never written to. `ajazz list` marks the interface.
- NOT_RUN on hardware for the L99 path. hidapi cannot check the 33-byte
  report sizes that the Windows app checks; interface 3 + usage is used.

# Resume — shared rules in Rust: ajazz-core + ajazz watch

- New crate rust/crates/ajazz-core (no device access, no clock):
  alerts (port of AlertPolicy.cs / ConnectionAlertPolicy.cs), monitor
  (Fresh / Cached / Disconnected state and events), schedule (15, 30,
  60, 120 s poll intervals). 11 tests mirror the C# alert checks.
- `ajazz watch [--interval S] [--count N]` polls every battery
  interface and prints only changes and alerts. A failed device listing
  is never taken for an unplugged receiver. Tests use a scripted fake
  HID system and a fake sleep, so they do not wait.
- The device commands now get HID and sleep through `ajazz_cli::System`.
- NOT_RUN on hardware. The tray apps do not use ajazz-core yet; C# and
  Rust rules are kept equal only by mirrored tests so far.

# Resume — Rust reads the real dock: ajazz list / battery

- New crate rust/crates/ajazz-hid (hidapi): lists HID interfaces and
  sends only the approved F7 battery request (65 then 67 bytes, 30 ms,
  read as report 05 then 00), same steps as the tray apps. macOS replies
  without the report ID are reframed (apex_request::frame_reply).
- `ajazz list [--all]` shows VID:PID, usage and name (no serial/path);
  `ajazz battery [--verbose]` prints the level and each reply. Exit 4 =
  no supported receiver. Supported: 3151:5007 dock, 3151:4026 cable.
- CI builds test binaries: Windows x64 (static CRT) and Intel macOS
  with minimum 10.13 verified by otool. Artifacts only, no release.
- NOT_RUN on hardware: Windows, High Sierra and modern macOS reads all
  need an owner run. `list --all` output is the way to find the IDs of
  the blue and orange AJ159 that the current apps do not see.

# Resume — S1 offline CLI (ajazz decode / replay)

- New crate rust/crates/ajazz-cli, binary `ajazz`: `decode` one saved
  reply or `replay` a file / stdin, for apex and aula-l99. No device
  access; list/battery need hidapi and a separate reviewed step.
- Exit codes: 0 all trusted, 1 usage/bad hex/no replies, 2 not trusted,
  3 output write/flush failed. Hex must be ASCII digits only (no +9).
  Baseline-only APEX values print as "not trusted".

# Resume — Rust corpus follows main after PR 402/403

- main e3138e6 changed BatteryReportParser.cs: report ID 00 valid, F7
  ready flag no longer a gate, sleeping mouse keeps "last known N%" in
  the reason. The merge tree failed 4 C# fixture cases, as designed.
- Corpus bumped to apex_feature_reports.v2.json (cases 010/013/014/022
  updated, 025-027 added); Rust decoder follows the new rules.
- Corpora moved to protocol/fixtures/ next to dock_battery_replies.json
  (no second fixture folder); Rust also replays the real dock captures.

# Resume — PROTO-01 slice 2: AULA L99 fixtures and decoder

- New `protocol/fixtures/aula_l99_battery_replies.v1.json`: 12 synthetic
  battery replies plus the single approved 33-byte battery query.
- Rust module `ajazz_protocol::aula_l99` follows AulaL99Protocol.cs:
  32-byte body or 33 bytes with report ID 00, command 20 01 00, value
  1..100; byte 0 means no reading. Only the exact query is approved.
- Shared strict replay helpers in Rust (tests/common) and C#
  (ProtocolFixtureReplay.RunApex/RunAula). C# compares percent only.
- Physical L99 behaviour (sleep, wake, shared receiver IDs) stays a
  hardware gate under KEY-01; this is offline replay only.

# Resume — PROTO-01 slice 1: shared fixtures and read-only Rust decoder

- New `fixtures/protocol/apex_feature_reports.v1.json` (now
  `protocol/fixtures/apex_feature_reports.v2.json`): 24 versioned
  feature-report 05 cases taken from existing C#/Swift/ObjC tests,
  each tagged synthetic or sanitized owner capture.
- New isolated `rust/` workspace with `ajazz-protocol`: no I/O, no
  unsafe, no runtime dependencies; follows BatteryReportParser.cs.
  Rust and C# tests both replay the same corpus.
- Drift recorded, not fixed: macOS parsers accept stripped `00 00 NN`
  replies and reject valid F7 replies. Needs hardware evidence first.
- Review fix: F7-length replies that fail F7 checks but pass the
  legacy `05 00 00 NN` rule are `baseline-only` (cases 023/024), never
  trusted. Open blocker: reject them in a reviewed parser-policy change.
  Both replay harnesses now fail on empty or malformed expectations.
- New offline workflow test-rust.yml (fmt, clippy, tests, pinned 1.97.0)
  for rust/** and fixtures/**; build.yml push paths include fixtures/**.
- No production code, release or HID command changes.

# Resume — beta.60 released; AJ159 physical battery acceptance open

- PR #97 merged e9c1f21acee64e51b7b064a97492e434ad41b52f.
  Windows 45247132617 and macOS 45247132614 CI PASS.
- beta.60 release workflow 45247584544 PASS. Windows Setup
  installation/uninstallation PASS; macOS universal bundle
  build 64 (macOS 13+ minimum) PASS. Latest beta.60 has six
  assets; all three binary SHA-256 manifest checks PASS.
- Changed rev0002 shared receiver label from asserted AJ179 to
  model unverified; owner can set AJ159 through Edit local name.
- F7 mouse-slot parser uses read/online/canSend/RF boot gates and
  1..100; no new HID commands. Synthetic 83% fixtures are not
  real proof. Owner Windows 11 F7 0/6, GearHub HAR mouse field
  still 0 despite some read-available flags.
- GitHub issue #53 updated and remains OPEN: live beta.60
  awake HID trace, official displayed percentage comparison,
  read-only optional GET report ID00 vs ID05 differential.
- Raw HAR stays private; only aggregate evidence committed.
- High Sierra v0.3.0-highsierra.5 separate, real iMac trace pending.
- Issue #93 full vendor GUI synchronous HID timeout unresolved.

# Resume — AJ159 APEX shared-receiver F7 forensics / beta.60 candidate

- Owner supplied 4 Windows 11 AJAZZ Tray logs and qmk.top1/2 HAR.
  beta.59 recognized 3151:5007 rev0002 as AJ179 while user has
  AJ159; the revision is not a unique model identifier.
- All six beta.59 SET F7 / GET 05 attempts succeeded, but 0/6
  had valid charge; prefix 05 00 00 00 01 00 01 02.
- New HAR captures include local GearHub gRPC-web-text HID traffic,
  unlike earlier network-only captures. Official GearHub F7 code
  parses read flag, mouse battery and mouse slot independently.
  In immediately paired F7 GETs the battery field was still zero.
- Source/docs/AJ159_APEX_F7_HAR_FORENSICS_20261123.md contains
  sanitized evidence; raw HAR never copied into GitHub.
- beta.60 candidate removes false AJ179 name for rev0002 and
  adds conservative mouse-specific F7 parser (gated by readable,
  online, canSend, RF boot and valid 1..100 percentage).
- Synthetic nonzero fixtures are NOT hardware confirmation; real
  AJ159 may remain Unknown until receiver yields a valid charge.
- No new outgoing vendor HID commands, timers or firmware writes.
  Windows/macOS CI, release verification and physical acceptance
  pending. Experimental High Sierra release remains .5.

# Resume — beta.59 released, hardware evidence and issue #93 open

- PR #95 merged 00a92da2202d561303005a355cdca6a611d3dd7f.
  Windows 45237176073 and macOS 45237175995 CI PASS.
- v0.3.0-beta.59 release workflow 45237573145 PASS, Windows Setup
  installation/uninstallation PASS, macOS universal build 63 PASS.
- Six published assets, Windows portable, Windows Setup and macOS
  universal ZIP redownloaded; all three SHA-256 files verify PASS.
  GitHub Latest = v0.3.0-beta.59.
- Individual receiver-disconnect override: AJAZZ receiver identity
  and AULA L99 slot inherit global default unless explicitly set.
  EN/RU/UA editor and persistence rollback, no new HID commands.
- Superseded stale beta.37 PR #48 closed (branch preserved); no
  outstanding current development PRs at this checkpoint.
- macOS High Sierra 10.13.6 / iMac Late 2013 uses separate
  experimental v0.3.0-highsierra.5, not macOS universal 13+.
- Physical acceptance pending: Windows 11 problem-mouse safe HID
  traces; AULA L99 sleep/wake and per-device disconnect alerts;
  real iMac .5 F7/05 status. Do not infer protocol details from HAR.
- Issue #93 remains open: full-vendor GUI capture uses an unbounded
  synchronous HID operation, unlike bounded opt-in CLI diagnostics.
- Offline tools ready in main: analyze_aula_sleep.py and
  compare_windows_hid_logs.py, with total 57 synthetic regressions.

# Resume — beta.59 per-device receiver disconnect candidate

- Main before branch: 1a0e018986ea617047ed9e39238a4a14aad48538.
  Current Latest beta.58, High Sierra experimental .5 separate.
- Found stale open PR #48 (beta.37). Global and per-device battery
  50/25/10 overrides already present in beta.58, but independent
  receiver-disconnect preference not present. Do not merge entire
  outdated PR, which conflicts heavily with newer code.
- New beta.59 candidate introduces DeviceDisconnectAlerts (optional
  per-device bool), inherits global default for all legacy settings,
  resolves AJAZZ receiver and AULA L99 alert choices.
- Device notifications editor supports separate disconnect
  inheritance and explicit per-device opt-in/off, EN/RU/UA.
  Threshold preferences persist and rollback together.
- No new vendor HID command, timer, Bluetooth consent, service or
  network request. Physical device notifications still unverified.
- Pending Windows/modern macOS CI, installer smoke, beta.59 release
  and SHA-256 download verification. Track issue #93 separately:
  full-vendor GUI capture can still hang in native synchronous HID.

# Resume — AJAZZ diagnostics roadmap checkpoint (2026-11-23)

- GitHub main: d860f5bcf34f75898eabadbc742178fab71f40ea
  before this documentation checkpoint. Latest stable-tagged beta
  v0.3.0-beta.58, six assets previously downloaded/checksummed PASS.
- Separate High Sierra Intel v0.3.0-highsierra.5; 10.13 deployment
  target and bounded --trace-hid --timeout 25 --output PATH.
  Real iMac Late 2013/10.13.6 battery compatibility still unverified.
- PR #90 merged 65a5cb729a44ccf36aec2e8f3b1177de49937b58:
  offline AULA awake/asleep/recovered clipboard analyzer, CI PASS.
- PR #91 merged b4c5fd17c4700793d726f0c3c8aa330fd381a0b6:
  stricter fresh timestamps, strictly increasing poll sequence,
  same app version and automatic-monitoring requirement, CI PASS.
- PR #92 merged d860f5bcf34f75898eabadbc742178fab71f40ea:
  Windows safe F7/05 report comparator, 57 offline Python tests,
  Windows/macOS/Python CIs PASS, no binary changes.
- Windows beta.58: --hid-diagnose --timeout 40 --output PATH;
  tools/Collect-AjazzHidDiagnostics.ps1 and
  tools/compare_windows_hid_logs.py (offline, no extra HID).
- Full-vendor GUI capture remains Yes/No gated but synchronous
  HidD_GetFeature can block indefinitely. GitHub issue #93 tracks
  bounded worker and acceptance tests. Do not call this fixed.
- Outstanding physical evidence: AULA L99 A01-A14, Windows 11
  affected mouse safe awake/sleep reports, iMac High Sierra .5
  trace. Never change F7/05 framing based solely on network HAR.

# Resume — Windows HID offline comparison candidate

- Latest release is v0.3.0-beta.58. PR #91 merged
  b4c5fd17c4700793d726f0c3c8aa330fd381a0b6, all CIs PASS.
- Windows 11 beta.57+ --hid-diagnose already generates bounded
  redacted local logs. New Python comparator reads awake/after-sleep
  and optional reconnect reports only, never opens USB or network.
- Classifies progress from HID enumeration/open through SET F7,
  GET 05 and verified parser output. No serials/vendor full reports.
- Fix PowerShell path escaping in Windows diagnostic documentation;
  add offline regressions and --help to test-tools CI.
- Pending CI and merge; await actual affected-mouse owner reports.
  No app binary or version change intended.

# Resume — AULA offline analyzer timeline validation

- PR #90 merged 65a5cb729a44ccf36aec2e8f3b1177de49937b58;
  Python, Windows and macOS CI PASS, analyzer shipped in main.
- Follow-up offline analysis found a false PASS possibility: an
  old last-good sample could masquerade as newly recovered.
- Enforce strictly newer poll times, exact fresh/last-good time,
  consistent app version, and automatic monitoring on all three
  checkpoints; add six synthetic tests.
- No HID or application binary changes; current Latest beta.58.
- Physical receiver identity cannot be proven by these summaries;
  await owner AULA and Windows/macOS physical diagnostic reports.

# Resume — AULA L99 offline sleep acceptance analyzer

- Latest release v0.3.0-beta.58, six assets and published SHA-256
  verified. PR #89 release checkpoint merged ffddcba12180c211.
- Current work: offline Python tool tools/analyze_aula_sleep.py
  accepts awake/asleep/recovered clipboard summaries from the
  AULA menu; no extra device commands or automatic polling.
- PASS / FAIL / NOT OBSERVED results, strict timestamp/charge
  validation, 24-hour cache expiry and unknown-presence logic.
- Offline regression tests added to .github/workflows/test-tools.yml.
  Await CI and PR merge; physical AULA L99 acceptance still pending.
- Separate owner tests remain: Windows 11 problem mouse beta.58
  HID diagnostics and macOS High Sierra .5 --trace-hid.

# Resume — beta.58 published and hardware acceptance pending

- PR #88 merged 5683dbec13bd4280bf06343d2ac0e68d2c3d15b9.
  Windows 45226029316 PASS and macOS 45226028910 PASS.
- beta.58 release workflow 45226467033 PASS, Windows installer
  install/uninstall PASS, universal macOS bundle build 62 PASS.
- Six published assets; Windows portable, Windows Setup and macOS
  universal ZIP downloaded and verified against their SHA-256 files.
  GitHub Latest = v0.3.0-beta.58.
- AULA L99: unknown USB presence hides value but does not destroy
  last-good sample. The same verified receiver may recover Cached;
  a known different receiver or confirmed disconnect resets cache.
  Hardware acceptance A01-A14 is not yet reported.
- Diagnostics already available:
  Windows --hid-diagnose --timeout 40 --output PATH (beta.57+);
  Windows helper tools/Collect-AjazzHidDiagnostics.ps1;
  High Sierra .5 --trace-hid --timeout 25 --output PATH.
- Affected mouse on Windows 11 and real iMac 10.13.6 still need
  physical device traces before changing protocol byte layout.

# Resume — beta.58 AULA L99 unknown-presence continuity candidate

- Inspected AulaL99Reader / AulaBatteryState / TrayAppContext.
  Unknown HID enumeration caused cache reset and second reset on
  same receiver return because previous LocalKey was absent.
- Candidate change: retain hidden last-known battery on uncertain
  enumeration; do not display/publish it while presence is unknown.
  Preserve only after same receiver is confirmed; reset on known
  absence, different confirmed receiver and opt-out.
- Added identity continuity test cases; no HID commands or timers
  modified. beta.58/version 62 candidate. CI and physical AULA
  acceptance remain pending.
- beta.57 release and PR #87 owner diagnostic helper already PASS,
  Latest remained beta.57 before this candidate.

# Resume — beta.57 released; Windows 11 owner diagnostics helper

- PR #86 merged fd9701671f3b3bd002916e7e6400ca554248a3b2.
- beta.57 release workflow 45221783995 PASS. Windows installer
  installation/removal smoke test PASS, macOS universal build 61 PASS.
- Three published binaries re-downloaded and SHA-256 verified:
  Windows portable, Windows Setup, macOS universal ZIP.
  Six assets published; Latest beta.57 confirmed.
- macOS runner switch to macos-15-intel solved hosted arm64 runner
  capacity timeouts. Modern macOS CI 45221233319 PASS.
- Next stage: tools/Collect-AjazzHidDiagnostics.ps1 provides
  Windows 11 owner awake/after-sleep/reconnect diagnostics with
  -DryRun, -SelfTest, unique report files and stable result codes.
- Physical Windows 11 and iMac 10.13.6 HID acceptance still
  pending; no raw HAR or private USB serials committed.

# Resume — beta.57 macOS runner capacity recovery

- PR #86 Windows CI PASS (45218093365).
- macOS 45218094411 failed to acquire hosted arm64 runner in 15m,
  GitHub annotation confirms arm64 capacity constraints.
- Changed modern macOS PR/release runner to available macos-15-intel
  to build universal arm64+x86_64 artifacts; CI still required.
- Current latest release is beta.56 until beta.57 release passes.

# Resume — Windows 11 bounded HID comparison beta.57 candidate

- High Sierra .5 published, verified ZIP SHA-256, bundle build 5,
  10.13 target and watchdog flags. Release workflow 45214211409 PASS.
- Windows 11 owner problem-mouse HAR remains network-only; no HID
  response was captured there.
- In progress: optional --hid-diagnose --output PATH --timeout 40 in
  WinExe with separate worker and immediate private local log.
  Redacted prefix of received HID bytes, stages of F7/05 and Win32
  errors; old raw GUI diagnostic remains separately opt-in.
- Explicit test worker timeout, file preservation and pure redaction
  tests added. Pending CI and beta.57 publication.
- No vendor command, parser, automatic HID polling or default
  background service changed.

# Resume — High Sierra bounded diagnostic audit candidate

- Deep audit of macos/high-sierra completed. Details in
  docs/HIGH_SIERRA_DIAGNOSTIC_AUDIT_20261123.md.
- Supervised CLI workers, immediate stdout/0600 file, exit 124 on
  timeout, 20s stalled tray status, release bundle version, watchdog
  regression tests and strict CLI mode validation.
- CLI: --trace-hid --timeout 25 --output PATH. Existing F7/05
  telemetry and conservative 1..100 parser are unchanged.
- Pending: Intel CI, modern macOS/Windows, separate prerelease and
  owner iMac hardware acceptance.
- HAR files from Windows 11 and macOS are network traffic only,
  not USB HID feature-report captures; no raw HAR published.

# Resume — iMac High Sierra owner trace pending

- Owner supplied qmk.top/v4 HAR from the problem mouse. It contains
  nine successful/cached GETs for frontend assets only (owner-confirmed
  Windows 11 / Chrome 157; ambiguous NT 10.0 User-Agent); no USB/HID
  capture, API battery call, model
  or percent. Raw HAR remains local and is NOT committed.
- Sanitized evidence: docs/QMK_V4_PROBLEM_MOUSE_HAR_20261123.md.
  Await actual WebHID console/device trace and owner iMac High Sierra
  --trace-hid; do not infer telemetry success/failure from HAR.


- Owner hardware report (Late 2013 iMac, macOS 10.13.6 17G14042):
  one matching FFFF:0002 HID collection for USB 3151:5007,
  battery unknown. Owner F7/05 trace not yet provided.
- PR #82 merged 18510a76e5ee3ba77e7837b1f7174d7d3ac3e879.
  High Sierra .4 release CI 45187068489 PASS; published ZIP,
  checksum and trace command reverified after download.
  Main latest Windows/macOS remains beta.56.
- PR #81 merged 17c679e18c6821482e92de09a7f2b6fdd5f26583.
  Hardware acceptance helper is available; next add opt-in
  --trace with compatible executable check and safe dry-run.
- Await real High Sierra --trace-hid response before changing
  HID parser or claiming successful battery monitoring.

# Resume — High Sierra on-device HID trace checkpoint

- Owner iMac Late 2013 / macOS 10.13.6 (17G14042) report:
  VID:PID 3151:5007, usage FFFF:0002, one HID collection, unknown
  battery. Discovery PASS, telemetry not yet verified.
- PR #80 merged 4a3ae29e14a224274be1cc388b650fd50e5321c9;
  separate v0.3.0-highsierra.3 CI publication succeeded.
- In progress: opt-in --trace-hid of the existing F7/05 battery query,
  bounded return codes, lengths, first eight response bytes only.
  Do not guess payload semantics or claim physical compatibility.

- PR #79 High Sierra Bluetooth lifecycle guards merged at
  34c0b2505cc89a7fe5242c6f1f24f86e5524ade5.
  Intel CI 45182624524 PASS, macOS 45182624492 PASS,
  Windows 45182624479 PASS.
- Experimental v0.3.0-highsierra.2 published, release workflow
  45183055223 PASS; downloaded ZIP and checksum verified.
- In progress: distinguish HID access/usage failures from absent or
  sleeping receivers; avoid false low-battery and disconnect alerts.
  Physical iMac Late 2013 / High Sierra acceptance is still pending.


- PR #78 merged at 2080f302281fc6e0bfe4f05669e20de8cf562410.
  High Sierra Intel CI 45178005476 PASS, modern macOS 45178005491
  PASS and Windows 45178005488 PASS.
- Experimental High Sierra v0.3.0-highsierra.1 release workflow
  45178458346 PASS. Both release assets verified after downloading.
  Main Latest remains v0.3.0-beta.56.
- Next task: guard the manual CoreBluetooth state and per-attempt
  timeout lifecycle; expand HID parser smoke testing; keep hardware
  acceptance explicitly pending.
- Physical High Sierra on iMac Late 2013 not yet tested.
  Do not claim live USB/BLE hardware compatibility.

# Resume — beta.56 publish and physical acceptance checkpoints

- beta.55 release 45150994852 PASS and all six assets verified.
  PR #75 final Windows 45150679762 / macOS 45150679558 PASS.
- PR #76 single-pass opted-in BLE scheduling final Windows
  45151826742 / macOS 45151826820 PASS; merged
  d26780312170a71e5c87a7dccd049bbe5fa36da1.
  beta.56 release workflow 45152156278 PASS; all six assets published.
- PRs #70–#72 offline optional HA MQTT policy, ACK ordering and TLS
  parameters have passed CI and merged. No live broker/credentials.
- Optional Windows resource/GDI/USER CSV comparator merged PR #74.
  Actual same-PC Windows CPU/RAM/GDI/USER observations not available.
- Open physical acceptance: AULA L99 prolonged sleep/recovery, two
  AJ159 (working/affected) redacted reports and HAR, mixed/multiple BLE
  and USB cases, actual Windows resource before/after measurements.
- No claim of measured CPU savings, physical hardware acceptance or
  completed Home Assistant integration; HID protocol remains unchanged.
