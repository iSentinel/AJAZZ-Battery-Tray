//! Keeps the local battery history files: one small text file per
//! device in the folder `history` next to the settings file.
//!
//! The files never leave this computer. Each holds at most 30 days; the
//! format is described in [`ajazz_core::history`].

use ajazz_core::history::{
    estimate_drain, format_row, parse_row, retain, should_record, Reading, Sample, HEADER,
};
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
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

/// Every readable observation in the file at `path`; none when there
/// is no file.
pub fn read_samples(path: &Path) -> Vec<Sample> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines().filter_map(parse_row).collect()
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

/// The history of one device.
#[derive(Debug)]
struct DeviceHistory {
    path: PathBuf,
    /// The newest observation in the file.
    last: Option<Sample>,
    /// When old lines were last removed.
    tidied: u64,
}

impl DeviceHistory {
    /// Open the history at `path`: drop lines that are too old or
    /// damaged and remember the newest one.
    fn open(path: PathBuf, now: u64) -> io::Result<Self> {
        let samples = retain(read_samples(&path), now);
        rewrite(&path, &samples)?;
        let last = samples.last().copied();
        let tidied = now;
        Ok(Self { path, last, tidied })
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
        Ok(())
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

    /// How many hours `device` still runs if the charge keeps going
    /// down as it did lately; `None` when there is too little to go by
    /// (see [`estimate_drain`]).
    pub fn hours_left(&self, device: &str, now: u64) -> Option<f64> {
        let samples = read_samples(&self.folder.join(file_name(device)));
        estimate_drain(&samples, now).map(|drain| drain.hours_left)
    }

    /// Write down what was seen for `device` at `now` (seconds since
    /// 1970 UTC). A line is added only when something changed or five
    /// minutes passed.
    pub fn record(&mut self, device: &str, now: u64, reading: Reading) -> io::Result<()> {
        if !self.devices.contains_key(device) {
            std::fs::create_dir_all(&self.folder)?;
            let path = self.folder.join(file_name(device));
            let opened = DeviceHistory::open(path, now)?;
            self.devices.insert(device.to_owned(), opened);
        }
        let sample = Sample { time: now, reading };
        let history = self.devices.get_mut(device);
        history.map_or(Ok(()), |history| history.record(sample))
    }
}
