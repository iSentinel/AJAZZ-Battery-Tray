//! The `watch` command: keep reading the battery and print changes.
//!
//! All decisions (what to show, when to alert) come from `ajazz-core`;
//! this file only polls, feeds the results in and prints the events.

use crate::device::open_backend;
use crate::{Failure, System, EXIT_OK};
use ajazz_core::alerts::Thresholds;
use ajazz_core::monitor::{BatteryState, Event, Monitor, PollResult};
use ajazz_core::schedule::{is_valid_interval, DEFAULT_INTERVAL};
use ajazz_hid::{query_battery, trusted_reading, HidBackend, InterfaceInfo, ReadOutcome};
use ajazz_protocol::Rejection;
use std::collections::BTreeMap;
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

/// Give every battery interface a short name that stays the same between
/// readings, such as `2.4 GHz dock 3151:5007 #1`. No serial or path.
fn named_endpoints(interfaces: &[InterfaceInfo]) -> Vec<(String, &InterfaceInfo)> {
    let mut seen: BTreeMap<(u16, u16), usize> = BTreeMap::new();
    let endpoints = interfaces.iter().filter(|info| info.is_battery_endpoint());
    endpoints
        .map(|info| {
            let number = seen.entry((info.vendor_id, info.product_id)).or_insert(0);
            *number += 1;
            let connection = info.connection().unwrap_or("device");
            let name = format!(
                "{connection} {:04X}:{:04X} #{number}",
                info.vendor_id, info.product_id
            );
            (name, info)
        })
        .collect()
}

/// Poll one battery interface and sum the outcome up for the monitor.
fn poll_endpoint(backend: &dyn HidBackend, info: &InterfaceInfo, system: &System) -> PollResult {
    let Ok(mut device) = backend.open(info.position) else {
        return PollResult::NoValue;
    };
    let attempts = query_battery(device.as_mut(), system.sleep);
    if let Some(reading) = trusted_reading(&attempts) {
        return PollResult::Fresh(reading.percent);
    }
    let asleep = attempts.iter().find_map(|attempt| match &attempt.outcome {
        ReadOutcome::Decoded {
            result: Err(Rejection::F7AsleepOrOffline { last_known }),
            ..
        } => Some(*last_known),
        _ => None,
    });
    match asleep {
        Some(last_known) => PollResult::Asleep { last_known },
        None => PollResult::NoValue,
    }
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

/// State kept between readings.
#[derive(Default)]
struct Watch {
    /// One monitor per named battery interface.
    monitors: BTreeMap<String, Monitor>,
    /// Whether "nothing found" was already printed.
    told_nothing_found: bool,
}

impl Watch {
    /// Poll every interface once. An interface seen before but absent
    /// now counts as a missing receiver; a failed device listing counts
    /// as "presence unknown" so it is never taken for an unplugged dock.
    fn poll_all(
        &self,
        backend: &dyn HidBackend,
        system: &System,
    ) -> Result<Vec<(String, PollResult)>, String> {
        let known = self.monitors.keys().cloned();
        let interfaces = match backend.interfaces() {
            Ok(interfaces) => interfaces,
            Err(error) => return Err(error.to_string()),
        };
        let mut results: Vec<(String, PollResult)> = named_endpoints(&interfaces)
            .into_iter()
            .map(|(name, info)| (name, poll_endpoint(backend, info, system)))
            .collect();
        let missing: Vec<String> = known
            .filter(|name| !results.iter().any(|(polled, _)| polled == name))
            .collect();
        let missing = missing.into_iter();
        results.extend(missing.map(|name| (name, PollResult::ReceiverMissing)));
        Ok(results)
    }

    /// Do one reading of every interface and print what changed.
    fn round(
        &mut self,
        backend: &dyn HidBackend,
        system: &System,
        stamp: &str,
        out: &mut impl Write,
    ) -> std::io::Result<()> {
        let results = match self.poll_all(backend, system) {
            Ok(results) => results,
            Err(error) => {
                writeln!(out, "{stamp} cannot read the device list: {error}")?;
                let names = self.monitors.keys().cloned();
                names
                    .map(|name| (name, PollResult::PresenceUnknown))
                    .collect()
            }
        };
        if results.is_empty() && !self.told_nothing_found {
            self.told_nothing_found = true;
            writeln!(
                out,
                "{stamp} no supported dock or cabled mouse found; waiting"
            )?;
        }
        for (name, result) in results {
            let monitor = self.monitors.entry(name.clone()).or_default();
            for event in monitor.apply(result, Thresholds::default()) {
                writeln!(out, "{stamp} {name}: {}", describe_event(event))?;
            }
        }
        out.flush()
    }
}

/// Run `ajazz watch [--interval SECONDS] [--count N]`.
pub(crate) fn run_watch(
    args: &[String],
    out: &mut impl Write,
    system: &System,
) -> Result<i32, Failure> {
    let options = parse_options(args)?;
    let (backend, _) = open_backend(system)?;
    let mut watch = Watch::default();
    let mut round = 0u32;
    loop {
        let label = stamp(round, options.interval);
        watch.round(backend.as_ref(), system, &label, out)?;
        round = round.saturating_add(1);
        if options.count.is_some_and(|count| round >= count) {
            return Ok(EXIT_OK);
        }
        (system.sleep)(Duration::from_secs(u64::from(options.interval)));
    }
}
