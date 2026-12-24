//! A copy of the user's choices: the settings file and the file with
//! the device names, kept in a folder next to them.
//!
//! Saving a copy and bringing it back are the same step in two
//! directions: the files that exist on one side take the place of the
//! ones on the other side, each in one step.

use crate::report_file::replace_report;
use std::io::ErrorKind;
use std::path::Path;

/// The files a copy holds.
pub const FILES: [&str; 2] = ["settings.txt", "device-names.txt"];

/// Copy the files of [`FILES`] that exist in `from` into `to`.
/// Returns how many were copied; 0 means there was nothing to copy.
///
/// A file missing in `from` is skipped and its counterpart in `to` is
/// left as it is. Each file is written in full to a new draft first, so
/// a failure never leaves a half written file behind.
pub fn copy_files(from: &Path, to: &Path) -> std::io::Result<usize> {
    let mut copied = 0;
    for name in FILES {
        match std::fs::read(from.join(name)) {
            Ok(content) => {
                replace_report(&to.join(name), &content)?;
                copied += 1;
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(copied)
}
