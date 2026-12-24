//! Looks for a newer version of this program when the user asks for it.
//!
//! The list of published versions is read from GitHub, once per click
//! in the menu and never by itself. The program only says what it
//! found and opens the page of the new version; it downloads and
//! installs nothing.
//!
//! The list is fetched by `curl`, a tool that is part of Windows and
//! macOS and common on Linux, so this program needs no network code of
//! its own. Only the numbers of a version are taken from the answer;
//! the address of its page is put together here.

use serde_json::Value;
use std::io::Read;
use std::process::{Command, Stdio};

/// Where GitHub lists the tags of this program. A tag is the mark that
/// each published version gets. This short list is used instead of the
/// list of releases, which holds all apps with all their files and
/// texts and is more than a megabyte long.
const TAGS_API: &str =
    "https://api.github.com/repos/iSentinel/AJAZZ-Battery-Tray/git/matching-refs/tags/rust-v";

/// Start of the address of a release page; the tag follows.
const RELEASE_PAGE: &str = "https://github.com/iSentinel/AJAZZ-Battery-Tray/releases/tag/";

/// Start of the tag of each version of this program. The other apps of
/// the project use tags like `v0.4.0`, which are left out here.
const TAG_START: &str = "rust-v";

/// What GitHub writes before the tag in its list.
const TAG_FOLDER: &str = "refs/tags/";

/// The longest answer that is read, in bytes.
const MAX_ANSWER: u64 = 1024 * 1024;

/// A version such as `1.2.3`.
type Version = [u32; 3];

/// What a look for a newer version found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// There is a newer version.
    Newer {
        /// Its version, such as `0.2.0`.
        version: String,
        /// The address of its page.
        page: String,
    },
    /// No newer version is published.
    NoNewer,
    /// GitHub could not be asked or gave an unusable answer.
    Failed,
}

/// Read a version: exactly three numbers with dots between them.
fn version_of(text: &str) -> Option<Version> {
    let digits = |part: &str| part.bytes().all(|sign| sign.is_ascii_digit());
    let number = |part: &str| part.parse().ok().filter(|_| digits(part));
    let numbers: Option<Vec<u32>> = text.split('.').map(number).collect();
    numbers?.try_into().ok()
}

/// The version of one entry of the list; `None` when its tag does not
/// belong to this program.
fn published(entry: &Value) -> Option<Version> {
    let tag = entry.get("ref")?.as_str()?.strip_prefix(TAG_FOLDER)?;
    version_of(tag.strip_prefix(TAG_START)?)
}

/// Compare the `installed` version with the list of tags as GitHub
/// sends it (`listing`; `None` when it could not be fetched).
pub fn compare(installed: &str, listing: Option<&[u8]>) -> Outcome {
    let entries = listing.and_then(|text| serde_json::from_slice::<Vec<Value>>(text).ok());
    let (Some(entries), Some(installed)) = (entries, version_of(installed)) else {
        return Outcome::Failed;
    };
    match entries.iter().filter_map(published).max() {
        Some(newest) if newest > installed => {
            let version = newest.map(|number| number.to_string()).join(".");
            let page = format!("{RELEASE_PAGE}{TAG_START}{version}");
            Outcome::Newer { version, page }
        }
        _ => Outcome::NoNewer,
    }
}

/// Fetch the list of tags with `curl`, the ready to start tool of
/// this system. Takes at most 15 seconds. `None` when anything failed
/// or the answer was too long.
pub fn fetch(mut curl: Command) -> Option<Vec<u8>> {
    // "--disable" must come first: it leaves out the user's own curl
    // settings. Only a secure connection is allowed.
    curl.args(["--disable", "--silent", "--fail", "--proto", "=https"])
        .args(["--max-time", "15"])
        .args(["--header", "Accept: application/vnd.github+json"])
        .arg(TAGS_API)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut running = curl.spawn().ok()?;
    let mut answer = Vec::new();
    let mut output = running.stdout.take()?.take(MAX_ANSWER + 1);
    let read = output.read_to_end(&mut answer);
    // Closing the output ends curl if it still has more to send.
    drop(output);
    let finished = running.wait().ok()?;
    let is_whole = read.is_ok() && answer.len() as u64 <= MAX_ANSWER;
    (finished.success() && is_whole).then_some(answer)
}
