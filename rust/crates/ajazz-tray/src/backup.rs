//! A copy of the user's choices: the settings file and the file with
//! the device names, kept in a folder next to them.
//!
//! Saving a copy and bringing it back are the same step in two
//! directions: afterwards the files on one side are exactly the ones
//! of the other side. A file that is missing on the giving side is
//! removed on the taking side too, so the two files always belong
//! together.
//!
//! Everything is read before anything is changed, and when a change
//! fails half-way the files already changed are put back.

use crate::report_file::replace_report;
use std::io::ErrorKind;
use std::path::Path;

/// The files a copy holds.
pub const FILES: [&str; 2] = ["settings.txt", "device-names.txt"];

/// Why a copy could not be made or brought back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyError {
    /// Nothing was changed: every file is as it was before.
    Unchanged,
    /// Some files were changed and could not be put back, so the two
    /// files may no longer belong together.
    Partial,
}

/// The content of each file of [`FILES`]; `None` for a missing file.
type Contents = Vec<Option<Vec<u8>>>;

/// Read the files of [`FILES`] in `folder`. A missing file or folder
/// is not an error.
fn read_all(folder: &Path) -> std::io::Result<Contents> {
    let read = |name: &str| match std::fs::read(folder.join(name)) {
        Ok(content) => Ok(Some(content)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    };
    FILES.into_iter().map(read).collect()
}

/// Make the file at `path` hold `content`, in one step; `None` removes
/// the file. This is the step [`copy_files`] uses for each file.
pub fn put_file(path: &Path, content: Option<&[u8]>) -> std::io::Result<()> {
    match content {
        Some(content) => replace_report(path, content),
        None => match std::fs::remove_file(path) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        },
    }
}

/// How one file is put in place; see [`put_file`].
pub type Put<'a> = &'a dyn Fn(&Path, Option<&[u8]>) -> std::io::Result<()>;

/// Put `contents` into `folder`, file by file. On a failure returns
/// how many files were handled before the one that failed.
fn put_all(folder: &Path, contents: &[Option<Vec<u8>>], put: Put) -> Result<(), usize> {
    for (index, (name, content)) in FILES.iter().zip(contents).enumerate() {
        put(&folder.join(name), content.as_deref()).map_err(|_| index)?;
    }
    Ok(())
}

/// Make the files of [`FILES`] in `to` the same as in `from`. Returns
/// how many files `from` has; 0 means there was nothing to copy and
/// nothing was changed.
pub fn copy_files(from: &Path, to: &Path) -> Result<usize, CopyError> {
    copy_files_with(from, to, &put_file)
}

/// [`copy_files`] with the step that puts one file in place given by
/// the caller, so a test can make that step fail.
pub fn copy_files_with(from: &Path, to: &Path, put: Put) -> Result<usize, CopyError> {
    let new = read_all(from).map_err(|_| CopyError::Unchanged)?;
    let count = new.iter().flatten().count();
    if count == 0 {
        return Ok(0);
    }
    // Kept so the files can be put back if a later step fails.
    let old = read_all(to).map_err(|_| CopyError::Unchanged)?;
    let Err(failed) = put_all(to, &new, put) else {
        return Ok(count);
    };
    // The step that failed changed nothing, so only the files before
    // it are put back.
    match put_all(to, &old[..failed], put) {
        Ok(()) => Err(CopyError::Unchanged),
        Err(_) => Err(CopyError::Partial),
    }
}
