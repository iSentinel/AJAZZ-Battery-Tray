//! What the tray keeps in Windows itself: the settings file, the
//! start-up entry in the registry and the system language.

use ajazz_tray::settings::Settings;
use ajazz_tray::startup::{command_for, is_command_for, ENTRY_NAME, RUN_KEY};
use ajazz_tray::texts::Language;
use std::path::PathBuf;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

/// The language Windows shows its own texts in (English if unknown).
pub(crate) fn language() -> Language {
    let locale = sys_locale::get_locale();
    locale.map_or(Language::English, |locale| Language::from_locale(&locale))
}

/// Where the settings file lives: `%APPDATA%\ajazz-tray\settings.txt`.
fn settings_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("ajazz-tray").join("settings.txt"))
}

/// Read the saved settings; defaults when there is no readable file.
pub(crate) fn load_settings() -> Settings {
    settings_path().map_or_else(Settings::default, |path| Settings::load(&path))
}

/// Save the settings. Returns false when they could not be saved.
pub(crate) fn save_settings(settings: Settings) -> bool {
    settings_path().is_some_and(|path| settings.save(&path).is_ok())
}

/// Full path of this program file, as text.
fn program_path() -> Option<String> {
    let path = std::env::current_exe().ok()?;
    path.to_str().map(str::to_owned)
}

/// True when Windows is set to start this very program file at sign-in.
pub(crate) fn starts_with_windows() -> bool {
    let read = || {
        let run = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(RUN_KEY, KEY_READ)
            .ok()?;
        let stored: String = run.get_value(ENTRY_NAME).ok()?;
        Some(is_command_for(&stored, &program_path()?))
    };
    read().unwrap_or(false)
}

/// Add or remove this program's start-up entry for the current user.
/// Needs no administrator rights. A failure is ignored; the menu then
/// keeps showing the real state.
pub(crate) fn set_starts_with_windows(enabled: bool) {
    let flags = KEY_READ | KEY_WRITE;
    let Ok(run) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, flags) else {
        return;
    };
    match (enabled, program_path()) {
        (true, Some(path)) => {
            let _ = run.set_value(ENTRY_NAME, &command_for(&path));
        }
        _ => {
            let _ = run.delete_value(ENTRY_NAME);
        }
    }
}
