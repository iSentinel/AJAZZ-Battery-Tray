# Experimental Rust core (stage S1)

Status: EXPERIMENT. Nothing here is built, shipped or loaded by the
Windows, macOS, High Sierra or Linux apps. The existing apps stay the
only supported versions. See the
[development plan](../docs/NEXT_DEVELOPMENT_PLAN.md) (task PROTO-01) and the
[Rust core architecture](../docs/RUST_CORE_ARCHITECTURE.md).

## What is here

| Crate | What it does |
| --- | --- |
| [`ajazz-protocol`](crates/ajazz-protocol) | Turns the receiver's battery reply (feature report `05`) into a percentage or a clear rejection reason. Read-only: it never opens a device and never sends a command. |

The decoder follows the Windows parser
(`src/AjazzBatteryTray/BatteryReportParser.cs`) exactly, including the
reason texts shown in diagnostics. Both are checked against the same
[shared fixture file](../fixtures/protocol/README.md).

## Requirements

- Rust stable with `cargo` (tested with 1.97). Install from <https://rustup.rs>.
- No device is needed. All tests are offline.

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

## Using the decoder

```rust
use ajazz_protocol::{decode_feature_report, Rejection};

match decode_feature_report(&[0x05, 0x00, 0x00, 0x49]) {
    Ok(reading) => println!("battery {}%", reading.percent),
    Err(Rejection::ZeroBatteryField) => println!("no link to the mouse"),
    Err(other) => println!("not trusted: {other}"),
}
```

A rejected reply never carries a percentage, so it cannot be shown as a
battery level by mistake.

## Rules for this folder

- No device I/O, unsafe code or new HID commands in `ajazz-protocol`.
- The decoder has no runtime dependencies. Tests may use `serde_json`
  to read the fixture file. `Cargo.lock` is committed so builds repeat.
- A change in decoding behaviour must change the fixture file first and
  pass in both Rust and C#.
- CI does not run these tests yet; adding a narrow Rust check is a
  separate reviewed step (see the qualification plan).

## Known differences found so far

The fixture file marks cases where the macOS parsers disagree with the
Windows reference (`known_drift`):

- macOS Swift and High Sierra Objective-C accept a reply with the report
  ID stripped (`00 00 <percent>`). Windows rejects it.
- The macOS parsers do not know the shared F7 status layout, so a valid
  F7 reply (for example 83 %) shows no battery there.

Which behaviour is right for each transport has to be confirmed on real
hardware before the shared decoder changes.
