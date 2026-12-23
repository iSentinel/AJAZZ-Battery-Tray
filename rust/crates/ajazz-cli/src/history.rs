//! `ajazz history <FILE>`: a short summary of a battery history file
//! written by the tray. Reads the file only; opens no device.

use crate::{Failure, EXIT_OK};
use ajazz_core::history::{estimate_drain, format_time, parse_row, Reading, Sample};
use std::io::Write;

/// The latest reading in words.
fn describe(reading: Reading) -> String {
    match reading {
        Reading::Online(percent) => format!("battery {percent}%"),
        Reading::Unavailable => "no fresh value (mouse asleep?)".to_owned(),
        Reading::Disconnected => "receiver unplugged".to_owned(),
    }
}

/// Write the summary of `samples` (oldest first, not empty).
fn write_summary(samples: &[Sample], out: &mut impl Write) -> std::io::Result<()> {
    let (Some(first), Some(last)) = (samples.first(), samples.last()) else {
        return Ok(());
    };
    writeln!(out, "lines read:  {}", samples.len())?;
    writeln!(out, "first line:  {}", format_time(first.time))?;
    writeln!(out, "last line:   {}", format_time(last.time))?;
    writeln!(out, "last state:  {}", describe(last.reading))?;
    // The estimate is the one the tray showed at the time of the last
    // line, so the same file always gives the same answer.
    match estimate_drain(samples, last.time) {
        Some(drain) => writeln!(
            out,
            "drain:       {:.1}% per hour over the last {} minutes; about {:.0} hours left at that rate",
            drain.percent_per_hour,
            drain.span_seconds / 60,
            drain.hours_left
        ),
        None => writeln!(
            out,
            "drain:       not enough measurements in a row for an estimate"
        ),
    }
}

/// Run `ajazz history <FILE>`.
pub(crate) fn run_history(args: &[String], out: &mut impl Write) -> Result<i32, Failure> {
    let [source] = args else {
        return Err(Failure::Usage("history needs exactly one file name".into()));
    };
    let text = std::fs::read_to_string(source)
        .map_err(|error| Failure::Usage(format!("cannot read {source}: {error}")))?;
    let mut samples: Vec<Sample> = text.lines().filter_map(parse_row).collect();
    if samples.is_empty() {
        return Err(Failure::Usage(format!(
            "{source} holds no battery history lines"
        )));
    }
    samples.sort_by_key(|sample| sample.time);
    write_summary(&samples, out)?;
    Ok(EXIT_OK)
}
