//! Lets only one copy of the program run for each user, so two copies
//! never ask the same dock at the same time.
//!
//! The running copy holds a lock on a small file next to the settings.
//! The system gives the lock back when the program ends in any way, so
//! a crash never blocks the next start.
//!
//! The Windows setup program (`installer/ajazz-tray.iss`) uses the same
//! file, so the program cannot start while it is replaced or removed.

use std::fs::{File, TryLockError};
use std::path::Path;

/// The answer to "may this copy run?".
#[derive(Debug)]
pub enum Claim {
    /// No other copy runs. Keep the file: the lock lasts as long as it.
    Only(File),
    /// Another copy, or the setup program, holds the lock.
    AlreadyRunning,
    /// The file or the lock cannot be used here. The program runs
    /// without this protection, because it is only a precaution.
    Unavailable,
}

/// Whether the Windows setup program holds the lock file. It opens the
/// file without sharing it while it replaces or removes the program.
fn is_held(error: &std::io::Error) -> bool {
    /// Windows: "the file is being used by another process".
    const SHARING_VIOLATION: i32 = 32;
    cfg!(windows) && error.raw_os_error() == Some(SHARING_VIOLATION)
}

/// Try to become the only running copy, with the lock file at `path`.
pub fn claim(path: &Path) -> Claim {
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let mut how = File::options();
    let file = match how.create(true).truncate(false).write(true).open(path) {
        Ok(file) => file,
        Err(error) if is_held(&error) => return Claim::AlreadyRunning,
        Err(_) => return Claim::Unavailable,
    };
    match file.try_lock() {
        Ok(()) => Claim::Only(file),
        Err(TryLockError::WouldBlock) => Claim::AlreadyRunning,
        Err(TryLockError::Error(_)) => Claim::Unavailable,
    }
}
