//! Saving the diagnostic report so an earlier report is never damaged.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Where the new report is written before it replaces the file at
/// `path`: the same name with this program's process number and `.new`
/// added, in the same folder. The number keeps two running copies of
/// the program from writing to the same draft.
fn draft_path(path: &Path) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(format!(".{}.new", std::process::id()));
    PathBuf::from(name)
}

/// Write `text` to a new file and make sure it is on the disk.
fn write_whole(draft: &Path, text: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(draft)?;
    file.write_all(text)?;
    file.sync_all()
}

/// Put a finished report at `path`.
///
/// The text goes to a draft file first and takes the place of the old
/// report in one step, only after it was written in full. If anything
/// fails, the old report stays exactly as it was and the draft is
/// removed.
pub fn replace_report(path: &Path, text: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let draft = draft_path(path);
    let moved = write_whole(&draft, text).and_then(|()| std::fs::rename(&draft, path));
    if moved.is_err() {
        let _ = std::fs::remove_file(&draft);
    }
    moved
}
