# Experimental Rust core (stage S1)

Status: EXPERIMENT. Nothing here is built, shipped or loaded by the
Windows, macOS, High Sierra or Linux apps. The existing apps stay the
only supported versions. See the
[development plan](../docs/NEXT_DEVELOPMENT_PLAN.md) (task PROTO-01) and the
[Rust core architecture](../docs/RUST_CORE_ARCHITECTURE.md). Both links
work once PR 406 is merged.

## What is here

| Crate | What it does |
| --- | --- |
| [`ajazz-protocol`](crates/ajazz-protocol) | Turns the receiver's battery reply (feature report `05`) into a percentage or a clear rejection reason. Module `aula_l99` does the same for the AULA L99 dongle and builds its single approved battery query. Module `dock_clock` builds and checks the "set the dock clock" message; `dock_screen` does the same for the charge picture on the dock screen, and `mouse_model` for the question which mouse is behind a dock. The crate never opens a device and never sends anything itself. |
| [`ajazz-core`](crates/ajazz-core) | The rules every app shares, with no device access and no clock: what to show after each reading (fresh, last known, unplugged), low battery alerts with their 5-point reset margin, the two-reading unplug confirmation and the allowed poll intervals. Ported from the Windows `AlertPolicy` and `ConnectionAlertPolicy`. |
| [`ajazz-hid`](crates/ajazz-hid) | The only crate that touches hardware. Lists HID interfaces, sends the one approved battery status request and, when asked, the dock clock message, the dock screen messages and the mouse model question through `hidapi` (Windows HID, macOS IOKit, Linux hidraw). Every outgoing report is checked first; paths and serial numbers stay inside. |
| [`ajazz-service`](crates/ajazz-service) | Polls every supported battery interface once per call, keeps one state per device and returns what changed. Used by `ajazz watch` and by the tray, so both always agree. Module `clock` sends the local time to every dock; `screen` keeps the charge or the panel on the dock screens; `load` measures processor and memory use. |
| [`ajazz-tray`](crates/ajazz-tray) | EXPERIMENT for Windows, macOS and Linux: a tray icon with the battery number, a tooltip and a small menu. See its [README](crates/ajazz-tray/README.md). It does not replace the C# tray app. |
| [`ajazz-cli`](crates/ajazz-cli) | `ajazz` tool: `list`, `battery` and `watch` for real devices, `decode` and `replay` for saved replies, with `--help` and stable exit codes. See its [README](crates/ajazz-cli/README.md) for download and test steps. |

The decoder follows the Windows parser
(`src/AjazzBatteryTray/BatteryReportParser.cs`) exactly, including the
reason texts shown in diagnostics. The AULA L99 rules follow
`src/AjazzBatteryTray/AulaL99Protocol.cs`. Rust and C# are checked against
the same [shared fixture files](../protocol/fixtures/README.md).

## Requirements

- On Linux: `sudo apt install libudev-dev` (needed by `hidapi`).
- Rust through `rustup` (<https://rustup.rs>). The version is pinned in
  `rust-toolchain.toml` (1.97.0); `rustup` installs it on first use.
- No device is needed for the tests: hardware is replaced by a fake.

## Commands

Run from this `rust/` folder:

```sh
cargo test --workspace --locked          # unit, fixture and robustness tests
cargo fmt --all -- --check               # formatting check
cargo clippy --workspace --all-targets -- -D warnings   # lint check
cargo doc --workspace --no-deps --open   # API documentation in a browser
```

The C# side of the same fixture check runs with the existing tests:

```sh
dotnet run -c Release --project tests/AjazzBatteryTray.Tests/AjazzBatteryTray.Tests.csproj
```

## Preparing a release

The workflow "Release experimental Rust apps" (`release-rust.yml`) is
started by hand on the Actions page of GitHub.

1. Raise `version` under `[workspace.package]` in `Cargo.toml` and run
   `cargo check` so that `Cargo.lock` follows. Merge that change.
2. Start the workflow without the "publish" mark. It runs all checks,
   packs one archive per system and lists the checksums. The files are in
   the run's artifact `rust-release`; nothing is published.
3. Start it again on `main` with the mark. It publishes a pre-release with
   the tag `rust-v<version>`. An existing tag is never used again. If the
   run stops after it made the tag, remove the tag and any unfinished
   draft on the Releases page by hand before the next try.

The Windows and macOS apps accept only tags like `v0.4.0`, so they do not
offer a Rust release as an update. The files are not signed.

## Resource use of the tray

Measured on 24 December 2026 with release builds, without any device and
with the window closed, on x64 build machines.

| What | Windows | Linux | Goal of the plan |
| --- | --- | --- | --- |
| From start to the icon | not measured | 0.14 to 0.37 s | under 0.5 s |
| Processor, share of one core | 0.013 % | at most 0.002 % | under 0.1 % |
| Memory of its own | 2.2 MiB | 15 MiB | 10 to 30 MiB |
| Memory with shared libraries | 12 MiB | 79 MiB | 10 to 30 MiB |
| Download | 3.9 MiB setup | 4.2 MiB archive | 5 to 15 MiB for Windows |

- Windows: one run of four minutes with a reading every 15 s, on commit
  `8f3f04b`: [build run](https://github.com/iSentinel/AJAZZ-Battery-Tray/actions/runs/51673165179),
  [table with all samples](https://github.com/iSentinel/AJAZZ-Battery-Tray/actions/runs/51673165179/artifacts/17805271445).
  Memory, handles, threads and window objects did not grow, but four
  minutes cannot rule out a slow leak. Every build repeats this; the
  numbers are in the run artifact `ajazz-tray-resources-windows-x64`.
- Linux: three runs of seven minutes with a reading every 30 or 60 s. In
  one more run with a reading every 15 s the program's own memory went from
  15,028 to 15,060 KiB between minute 5 and minute 18. That is too short to
  tell whether it keeps growing.

The goals come from
[the qualification plan](../docs/RUST_QUALIFICATION_PLAN.md), which leaves
open how memory is counted. The libraries, on Linux mostly GTK, are shared
with other programs. Not measured yet: devices attached, the open window,
macOS, and a run of 168 hours.

## Using the decoder

```rust
use ajazz_protocol::{decode_feature_report, Rejection};

match decode_feature_report(&[0x05, 0x00, 0x00, 0x49]) {
    Ok(reading) if reading.is_trusted() => println!("battery {}%", reading.percent),
    Ok(_) => println!("accepted by the old rules only; not shown"),
    Err(Rejection::ZeroBatteryField) => println!("no link to the mouse"),
    Err(other) => println!("not trusted: {other}"),
}
```

A rejected reply never carries a percentage. An accepted reply also says
how far it can be relied on (`trust`): only `Trust::Trusted` values may be
shown, stored or used for alerts. `Trust::BaselineOnly` exists so this
crate can be compared with the Windows parser; see the blocker below.

## Rules for this folder

- No device I/O and no unsafe code in `ajazz-protocol`.
- Device I/O lives only in `ajazz-hid`. It may send only requests that
  `ajazz_protocol::apex_request::is_approved_request` accepts (today: the
  battery status request) and, through a separate device opened only
  for a dock, the clock message that
  `ajazz_protocol::dock_clock::is_approved_clock` accepts, the screen
  messages that `ajazz_protocol::dock_screen::is_approved_message`
  accepts and the question about the mouse model that
  `ajazz_protocol::mouse_model::is_approved_model_request` accepts. A
  new command needs its own reviewed change.
- No crate here uses `unsafe`; the operating system calls are inside the
  `hidapi` dependency.
- The decoder has no runtime dependencies. Tests may use `serde_json`
  to read the fixture file. `Cargo.lock` is committed so builds repeat.
- A change in decoding behaviour must change the fixture file first and
  pass in both Rust and C#.
- CI runs the same three checks in `.github/workflows/test-rust.yml` when
  `rust/` or `protocol/fixtures/` change, then builds test copies of
  `ajazz` for Windows x64 and Intel macOS (minimum 10.13, checked in the
  binary). These are run artifacts for hardware testing, not a release.

## Known differences found so far

### Open blocker: F7 look-alike replies (PROTO-01 parser policy)

The Windows parser, and this crate in order to match it, read byte 3 of a
reply that has F7 length (10 bytes or more) but fails the F7 checks, for
example a keyboard-only slot (`05 00 00 53 01 00 01 01 00 00`) or a flag
byte above 1 (`05 00 00 53 01 02 01 02 00 00`). Both give 83 %. This is an
existing weakness of the Windows parser, also noted in PR 99, not a new
one. Here such values are marked `Trust::BaselineOnly` and fixture
outcome `baseline-only` (cases `apex-v1-023`, `apex-v1-024`). Nothing
uses this crate live. Rejecting these replies in the Windows parser needs
its own reviewed parser-policy change.

### Differences from the macOS parsers

The fixture file marks cases where the macOS parsers disagree with the
Windows reference (`known_drift`):

- macOS Swift and High Sierra Objective-C accept a reply with the report
  ID stripped (`00 00 <percent>`). Windows rejects it.
- The macOS parsers do not know the shared F7 status layout, so a valid
  F7 reply (for example 83 %) shows no battery there.

Which behaviour is right for each transport has to be confirmed on real
hardware before the shared decoder changes.
