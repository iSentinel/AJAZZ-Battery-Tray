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
}
