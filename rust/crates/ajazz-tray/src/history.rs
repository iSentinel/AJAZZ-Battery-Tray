//! Keeps the local battery history files: one small text file per
//! device in the folder `history` next to the settings file.
//!
//! The files never leave this computer. Each holds at most 30 days; the
//! format is described in [`ajazz_core::history`].

use ajazz_core::history::{
    estimate_drain, format_row, parse_row, retain, should_record, Reading, Sample, HEADER,
    KEEP_ROWS, KEEP_SECONDS, MAX_GAP_SECONDS,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

/// Old lines are removed from a file once in this many seconds (a day).
const TIDY_EVERY_SECONDS: u64 = 24 * 60 * 60;

/// The file name for a device name: letters and digits stay, everything
/// else becomes `-`, so `2.4 GHz dock 3151:5007 #1` gives
/// `2-4-GHz-dock-3151-5007--1.csv`.
pub fn file_name(device: &str) -> String {
    let safe = |letter: char| {
        if letter.is_ascii_alphanumeric() {
            letter
        } else {
            '-'
        }
    };
    let name: String = device.chars().map(safe).collect();
    format!("{name}.csv")
}

/// Every usable line of the file at `path`; none when there is no file.
/// A file that is there but cannot be read is an error, so it is never
/// mistaken for an empty one and written over.
fn load_samples(path: &Path) -> io::Result<Vec<Sample>> {
    let bytes = match std::fs::read(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
        read => read?,
    };
    // A damaged character costs its own line only.
    let text = String::from_utf8_lossy(&bytes);
    Ok(text.lines().filter_map(parse_row).collect())
}

/// Every readable observation in the file at `path`; none when there
/// is no file or it cannot be read.
pub fn read_samples(path: &Path) -> Vec<Sample> {
    load_samples(path).unwrap_or_default()
}

/// Replace the file at `path` with the header and `samples`, all or
/// nothing: the text goes to a new file first and is then put in place
/// in one step.
fn rewrite(path: &Path, samples: &[Sample]) -> io::Result<()> {
    let draft = path.with_extension("csv.new");
    let mut file = File::create(&draft)?;
    writeln!(file, "{HEADER}")?;
    for sample in samples {
        writeln!(file, "{}", format_row(*sample))?;
    }
    file.sync_all()?;
    drop(file);
    std::fs::rename(&draft, path)
}

/// Add the observations in the file `other` to the file at `path`, for
/// example those of the regular app. Lines too old to keep at `now` are
/// left out; `other` is only read. Nothing happens when it has none.
/// Doing this again adds nothing: a second that already has a line in
/// the file at `path` gets no other one.
pub fn add_from(path: &Path, other: &Path, now: u64) -> io::Result<()> {
    let mut samples = load_samples(path)?;
    let times: BTreeSet<u64> = samples.iter().map(|sample| sample.time).collect();
    let mut added = load_samples(other)?;
    added.retain(|sample| !times.contains(&sample.time));
    if added.is_empty() {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    samples.append(&mut added);
    rewrite(path, &retain(samples, now))
}

/// Add `sample` to `stretch`, the latest run of measurements that an
/// estimate can be based on.
///
/// A reading that is not a measurement ends the run. A measurement
/// that does not follow on from the last one (charge went up, clock
/// went back, more than 15 minutes later) starts a new run. The run
/// never holds more than the history file keeps: lines older than 30
/// days and lines beyond the 20 000 newest are dropped.
fn extend_stretch(stretch: &mut Vec<Sample>, sample: Sample) {
    let Reading::Online(percent) = sample.reading else {
        stretch.clear();
        return;
    };
    let follows_on = stretch.last().is_none_or(|last| {
        let lower = matches!(last.reading, Reading::Online(before) if percent <= before);
        lower && sample.time > last.time && sample.time - last.time <= MAX_GAP_SECONDS
    });
    if !follows_on {
        stretch.clear();
    }
    stretch.push(sample);
    let oldest = sample.time.saturating_sub(KEEP_SECONDS);
    let too_old = stretch.iter().take_while(|kept| kept.time < oldest).count();
    let too_many = stretch.len().saturating_sub(KEEP_ROWS);
    stretch.drain(..too_old.max(too_many));
}

/// The history of one device.
#[derive(Debug)]
struct DeviceHistory {
    path: PathBuf,
    /// The newest observation in the file.
    last: Option<Sample>,
    /// When old lines were last removed.
    tidied: u64,
    /// The latest run of measurements in the file, kept in memory so
    /// the file is not read again at every reading.
    stretch: Vec<Sample>,
}

impl DeviceHistory {
    /// Open the history at `path`: drop lines that are too old or
    /// damaged and remember the newest ones.
    fn open(path: PathBuf, now: u64) -> io::Result<Self> {
        let samples = retain(load_samples(&path)?, now);
        rewrite(&path, &samples)?;
        let mut stretch = Vec::new();
        for sample in &samples {
            extend_stretch(&mut stretch, *sample);
        }
        Ok(Self {
            path,
            last: samples.last().copied(),
            tidied: now,
            stretch,
        })
    }

    /// Add `sample` when it says something new.
    fn record(&mut self, sample: Sample) -> io::Result<()> {
        let day_passed = sample.time.saturating_sub(self.tidied) >= TIDY_EVERY_SECONDS;
        if day_passed || sample.time < self.tidied {
            *self = Self::open(self.path.clone(), sample.time)?;
        }
        if !should_record(self.last, sample) {
            return Ok(());
        }
        let mut file = OpenOptions::new().append(true).open(&self.path)?;
        writeln!(file, "{}", format_row(sample))?;
        self.last = Some(sample);
        extend_stretch(&mut self.stretch, sample);
        Ok(())
    }

    /// Record `sample` and say how many hours are left. After a failed
    /// write nothing in memory is trusted any more.
    fn record_and_estimate(&mut self, sample: Sample) -> io::Result<Option<f64>> {
        if let Err(error) = self.record(sample) {
            self.stretch.clear();
            return Err(error);
        }
        if !matches!(sample.reading, Reading::Online(_)) {
            return Ok(None);
        }
        let drain = estimate_drain(&self.stretch, sample.time);
        Ok(drain.map(|drain| drain.hours_left))
    }
}

/// The histories of all devices in one folder.
#[derive(Debug)]
pub struct History {
    folder: PathBuf,
    devices: BTreeMap<String, DeviceHistory>,
}

impl History {
    /// Keep the history files in `folder` (made on first use).
    pub fn new(folder: PathBuf) -> Self {
        let devices = BTreeMap::new();
        Self { folder, devices }
    }

    /// The folder with the history files.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Write down what was seen for `device` at `now` (seconds since
    /// 1970 UTC). A line is added only when something changed or five
    /// minutes passed.
    ///
    /// Returns how many hours the device still runs if the charge keeps
    /// going down as it did lately (see [`estimate_drain`]). There is
    /// an estimate only when `reading` is a measurement and the history
    /// was written; a failed write gives the error and no estimate.
    pub fn record(&mut self, device: &str, now: u64, reading: Reading) -> io::Result<Option<f64>> {
        if !self.devices.contains_key(device) {
            std::fs::create_dir_all(&self.folder)?;
            let path = self.folder.join(file_name(device));
            let opened = DeviceHistory::open(path, now)?;
            self.devices.insert(device.to_owned(), opened);
        }
        let sample = Sample { time: now, reading };
        let history = self.devices.get_mut(device);
        history.map_or(Ok(None), |history| history.record_and_estimate(sample))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn online(time: u64, percent: u8) -> Sample {
        let reading = Reading::Online(percent);
        Sample { time, reading }
    }

    #[test]
    fn a_break_of_more_than_fifteen_minutes_starts_a_new_run() {
        let mut stretch = Vec::new();
        extend_stretch(&mut stretch, online(0, 60));
        extend_stretch(&mut stretch, online(MAX_GAP_SECONDS, 59));
        assert_eq!(stretch.len(), 2);
        extend_stretch(&mut stretch, online(2 * MAX_GAP_SECONDS + 1, 58));
        assert_eq!(stretch, [online(2 * MAX_GAP_SECONDS + 1, 58)]);
    }

    #[test]
    fn a_long_steady_run_holds_no_more_than_the_file_keeps() {
        // One line every five minutes at the same charge for 40 days.
        let mut stretch = Vec::new();
        let last = 40 * 24 * 12;
        for step in 0..=last {
            extend_stretch(&mut stretch, online(step * 300, 80));
        }
        let now = last * 300;
        assert_eq!(
            stretch.first().map(|kept| kept.time),
            Some(now - KEEP_SECONDS)
        );
        assert_eq!(stretch.len() as u64, KEEP_SECONDS / 300 + 1);
        // The same lines as a history file would keep.
        let all = (0..=last).map(|step| online(step * 300, 80)).collect();
        assert_eq!(stretch, retain(all, now));

        // More lines than the file keeps, one a second.
        let mut stretch = Vec::new();
        for second in 0..KEEP_ROWS as u64 + 10 {
            extend_stretch(&mut stretch, online(second, 80));
        }
        assert_eq!(stretch.len(), KEEP_ROWS);
        assert_eq!(stretch[0].time, 10);
    }
}
