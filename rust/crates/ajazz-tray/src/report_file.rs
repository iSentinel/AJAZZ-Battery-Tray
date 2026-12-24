//! Saving the diagnostic report so no other file is ever damaged: not
//! an earlier report and not a file that happens to sit where the new
//! report is written first.

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// How many draft names are tried before giving up.
const DRAFT_TRIES: u32 = 16;

/// The draft name number `attempt` for the report at `path`: the same
/// name with this program's process number, the attempt number and
/// `.new` added, in the same folder.
pub fn draft_path(path: &Path, attempt: u32) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(format!(".{}.{attempt}.new", std::process::id()));
    PathBuf::from(name)
}

/// Create a draft file that did not exist before.
///
/// The file is opened in "create new" mode, which fails when anything
/// already has that name, including a link to another file. So an
/// existing file is never opened, emptied or followed. A taken name is
/// skipped and the next one is tried.
///
/// With `private`, only the current user may read the file (Unix
/// systems; on Windows the user's own folders are private already).
/// This is set while the draft is still empty.
fn create_draft(path: &Path, private: bool) -> std::io::Result<(File, PathBuf)> {
    let mut how = OpenOptions::new();
    how.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        std::os::unix::fs::OpenOptionsExt::mode(&mut how, 0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    for attempt in 0..DRAFT_TRIES {
        let draft = draft_path(path, attempt);
        match how.open(&draft) {
            Ok(file) => return Ok((file, draft)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        ErrorKind::AlreadyExists,
        "every draft name for the report is taken",
    ))
}

/// Put a finished report at `path`.
///
/// The text goes to a new draft file first and takes the place of the
/// old report in one step, only after it was written in full. If
/// anything fails, the old report stays exactly as it was. Only the
/// draft made by this call is removed; files that were there before are
/// left alone.
pub fn replace_report(path: &Path, text: &[u8]) -> std::io::Result<()> {
    replace(path, text, false)
}

/// Like [`replace_report`], for a file with a secret: on Unix systems
/// only the current user may read it.
pub fn replace_private(path: &Path, text: &[u8]) -> std::io::Result<()> {
    replace(path, text, true)
}

/// Put `text` at `path` through a new draft file, in one step.
fn replace(path: &Path, text: &[u8], private: bool) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let (mut file, draft) = create_draft(path, private)?;
    let written = file.write_all(text).and_then(|()| file.sync_all());
    drop(file);
    let moved = written.and_then(|()| std::fs::rename(&draft, path));
    if moved.is_err() {
        let _ = std::fs::remove_file(&draft);
    }
    moved
}
