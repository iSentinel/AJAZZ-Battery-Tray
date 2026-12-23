//! The `watch` command: keep reading the battery and print changes.
//!
//! Polling and all decisions (what to show, when to alert) come from
//! `ajazz-service` and `ajazz-core`; this file only prints the events.

use crate::device::open_backend;
use crate::{Failure, System, EXIT_OK};
use ajazz_core::monitor::{BatteryState, Event};
use ajazz_core::schedule::{is_valid_interval, DEFAULT_INTERVAL};
use ajazz_hid::HidBackend;
use ajazz_service::Service;
use std::io::Write;
use std::time::Duration;

/// Options of `ajazz watch`.
#[derive(Debug, PartialEq, Eq)]
struct Options {
    /// Seconds between readings.
    interval: u32,
    /// Stop after this many readings; `None` means run until stopped.
    count: Option<u32>,
}

/// Read `--interval SECONDS` and `--count N` in any order.
fn parse_options(args: &[String]) -> Result<Options, Failure> {
    let mut options = Options {
        interval: DEFAULT_INTERVAL,
        count: None,
    };
    let usage = |text: &str| Failure::Usage(text.to_owned());
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        let value = rest.next().and_then(|text| text.parse::<u32>().ok());
        match (flag.as_str(), value) {
            ("--interval", Some(seconds)) if is_valid_interval(seconds) => {
                options.interval = seconds;
            }
            ("--interval", _) => return Err(usage("--interval must be 15, 30, 60 or 120")),
            ("--count", Some(number)) if number > 0 => options.count = Some(number),
            ("--count", _) => return Err(usage("--count must be a whole number above 0")),
            _ => return Err(usage("watch accepts only --interval SECONDS and --count N")),
        }
    }
    Ok(options)
}

/// Text for one event.
fn describe_event(event: Event) -> String {
    match event {
        Event::StateChanged(BatteryState::Fresh { percent }) => format!("battery {percent}%"),
        Event::StateChanged(BatteryState::Cached { percent }) => {
            format!("no fresh value (mouse asleep?); last known {percent}%")
        }
        Event::StateChanged(BatteryState::Unknown) => "battery unknown".into(),
        Event::StateChanged(BatteryState::Disconnected) => "receiver unplugged".into(),
        Event::LowBattery { below } => format!("ALERT: battery below {below}%"),
        Event::ReceiverDisconnected => "ALERT: receiver disconnected".into(),
    }
}

/// Time since the start as `[+HH:MM:SS]`, counted from the readings made.
fn stamp(round: u32, interval: u32) -> String {
    let seconds = u64::from(round) * u64::from(interval);
    format!(
        "[+{:02}:{:02}:{:02}]",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

/// Do one reading of every interface and print what changed.
/// `told_nothing_found` remembers that "nothing found" was printed.
fn poll_and_print(
    service: &mut Service,
    backend: &dyn HidBackend,
    system: &System,
    stamp: &str,
    told_nothing_found: &mut bool,
    out: &mut impl Write,
) -> std::io::Result<()> {
    match service.poll(backend, system.sleep) {
        Ok(updates) => {
            if updates.is_empty() && !*told_nothing_found {
                *told_nothing_found = true;
                writeln!(
                    out,
                    "{stamp} no supported dock or cabled mouse found; waiting"
                )?;
            }
            for update in updates {
                for event in update.events {
                    let name = &update.name;
                    writeln!(out, "{stamp} {name}: {}", describe_event(event))?;
                }
            }
        }
        Err(error) => writeln!(out, "{stamp} cannot read the device list: {error}")?,
    }
    out.flush()
}

/// Run `ajazz watch [--interval SECONDS] [--count N]`.
pub(crate) fn run_watch(
    args: &[String],
    out: &mut impl Write,
    system: &System,
) -> Result<i32, Failure> {
    let options = parse_options(args)?;
    let (backend, _) = open_backend(system)?;
    let mut service = Service::new();
    let mut told_nothing_found = false;
    let mut round = 0u32;
    loop {
        let label = stamp(round, options.interval);
        let backend = backend.as_ref();
        poll_and_print(
            &mut service,
            backend,
            system,
            &label,
            &mut told_nothing_found,
            out,
        )?;
        round = round.saturating_add(1);
        if options.count.is_some_and(|count| round >= count) {
            return Ok(EXIT_OK);
        }
        (system.sleep)(Duration::from_secs(u64::from(options.interval)));
    }
}
