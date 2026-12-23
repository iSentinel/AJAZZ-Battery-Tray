//! The few choices the tray remembers between starts.
//!
//! They are kept as a small text file, one `name=value` per line, so a
//! user can read and fix it by hand:
//!
//! ```text
//! aula_l99=true
//! interval=60
//! language=auto
//! ```

use crate::texts::Language;
use ajazz_core::schedule::{normalize_interval, DEFAULT_INTERVAL};
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// What the user chose in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// Also read the AULA L99 keyboard dongle.
    pub aula_l99: bool,
    /// Seconds between battery readings: 15, 30, 60 or 120.
    pub interval: u32,
    /// Language of the texts; `None` means "same as Windows".
    pub language: Option<Language>,
}

impl Default for Settings {
    /// Keyboard off, one reading every 30 seconds, language of Windows.
    fn default() -> Self {
        Self {
            aula_l99: false,
            interval: DEFAULT_INTERVAL,
            language: None,
        }
    }
}

impl Settings {
    /// Read settings from the text of a settings file.
    ///
    /// Never fails: unknown lines are skipped and a missing or wrong
    /// value falls back to its default, so a damaged file cannot stop
    /// the program or turn the keyboard on by accident.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines() {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            match (name.trim(), value.trim()) {
                ("aula_l99", value) => settings.aula_l99 = value == "true",
                ("interval", value) => {
                    let seconds = value.parse().unwrap_or(DEFAULT_INTERVAL);
                    settings.interval = normalize_interval(seconds);
                }
                ("language", value) => settings.language = Language::from_code(value),
                _ => {}
            }
        }
        settings
    }

    /// The text to store in the settings file.
    pub fn to_text(&self) -> String {
        let language = self.language.map_or("auto", Language::code);
        format!(
            "aula_l99={}\ninterval={}\nlanguage={language}\n",
            self.aula_l99, self.interval
        )
    }

    /// Read the settings file at `path`; defaults when there is no
    /// readable file.
    pub fn load(path: &Path) -> Self {
        let saved = std::fs::read_to_string(path).ok();
        saved.map_or_else(Self::default, |saved| Self::parse(&saved))
    }

    /// Save the settings to the file at `path`, all or nothing.
    ///
    /// The text is first written in full to a new file next to it, and
    /// only then put in place of the old file in one step. So the old
    /// file is never left half written: after a failure it still holds
    /// the earlier choices, and the caller gets the error to show.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let draft = draft_path(path);
        let mut file = File::create(&draft)?;
        file.write_all(self.to_text().as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&draft, path)
    }
}

/// Where the new text is written before it replaces the file at `path`:
/// the same name with `.new` added, in the same folder.
fn draft_path(path: &Path) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(".new");
    PathBuf::from(name)
}
