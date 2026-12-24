//! Lets only one copy of the program run for each user, so two copies
//! never ask the same dock at the same time.
//!
//! The running copy holds a lock on a small file next to the settings.
//! The system gives the lock back when the program ends in any way, so
//! a crash never blocks the next start.

use std::fs::{File, TryLockError};
use std::path::Path;

/// The answer to "may this copy run?".
#[derive(Debug)]
pub enum Claim {
    /// No other copy runs. Keep the file: the lock lasts as long as it.
    Only(File),
    /// Another copy holds the lock.
    AlreadyRunning,
    /// The file or the lock cannot be used here. The program runs
    /// without this protection, because it is only a precaution.
    Unavailable,
}

/// Try to become the only running copy, with the lock file at `path`.
pub fn claim(path: &Path) -> Claim {
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let mut how = File::options();
    let Ok(file) = how.create(true).truncate(false).write(true).open(path) else {
        return Claim::Unavailable;
    };
    match file.try_lock() {
        Ok(()) => Claim::Only(file),
        Err(TryLockError::WouldBlock) => Claim::AlreadyRunning,
        Err(TryLockError::Error(_)) => Claim::Unavailable,
    }
}
