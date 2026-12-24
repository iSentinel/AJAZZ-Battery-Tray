//! Looks for a newer version of this program: when the user asks for
//! it, and once a day if the user turned that on.
//!
//! The list of published releases is read from GitHub. The program only
//! says what it found and, after a click in the menu, opens the page of
//! the new version; it downloads and installs nothing.
//!
//! The list is fetched by `curl`, a tool that is part of Windows and
//! macOS and common on Linux, so this program needs no network code of
//! its own. Only the numbers of a version are taken from the answer;
//! the address of its page is put together here.

use serde_json::Value;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Where GitHub lists the newest releases of the project, of all its
/// apps. A list of tags would be shorter, but a tag can exist without a
/// published release. GitHub gives at most 100 releases at a time, so
/// `curl` turns `[1-3]` into three requests, one after the other.
const RELEASES_API: &str =
    "https://api.github.com/repos/iSentinel/AJAZZ-Battery-Tray/releases?per_page=100&page=[1-3]";

/// The most releases that the requests above can give.
const MOST_RELEASES: usize = 300;

/// Start of the address of a release page; the tag follows.
const RELEASE_PAGE: &str = "https://github.com/iSentinel/AJAZZ-Battery-Tray/releases/tag/";

/// Start of the tag of each version of this program. The other apps of
/// the project use tags like `v0.4.0`, which are left out here.
const TAG_START: &str = "rust-v";

/// The longest answer that is read, in bytes. The list held 1.5 million
/// bytes for 72 releases in December 2026.
const MAX_ANSWER: u64 = 8 * 1024 * 1024;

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

/// Read a version: exactly three numbers with dots between them, each
/// written the usual way (not `+1` or `01`), so that the text made from
/// the numbers is always the same as the text that was read.
fn version_of(text: &str) -> Option<Version> {
    let number = |part: &str| {
        let value: u32 = part.parse().ok()?;
        (value.to_string() == part).then_some(value)
    };
    let numbers: Option<Vec<u32>> = text.split('.').map(number).collect();
    numbers?.try_into().ok()
}

/// The version of one entry of the list; `None` for a release of
/// another app and for a draft.
fn published(entry: &Value) -> Option<Version> {
    let is_public = entry.get("draft")?.as_bool() == Some(false);
    let tag = entry.get("tag_name")?.as_str()?;
    version_of(tag.strip_prefix(TAG_START)?).filter(|_| is_public)
}

/// All entries of the lists in `text`; `None` when there is no list or
/// something else is among them.
fn entries_of(text: &[u8]) -> Option<Vec<Value>> {
    let lists = serde_json::Deserializer::from_slice(text).into_iter::<Vec<Value>>();
    let lists: Vec<Vec<Value>> = lists.collect::<Result<_, _>>().ok()?;
    (!lists.is_empty()).then(|| lists.concat())
}

/// Compare the `installed` version with the releases as GitHub sends
/// them (`listing`: one or more lists, one after the other; `None` when
/// they could not be fetched).
///
/// When nothing newer is found and there may be more releases than were
/// asked for, the outcome is `Failed`: "no newer version" would be a guess.
pub fn compare(installed: &str, listing: Option<&[u8]>) -> Outcome {
    let entries = listing.and_then(entries_of);
    let (Some(entries), Some(installed)) = (entries, version_of(installed)) else {
        return Outcome::Failed;
    };
    match entries.iter().filter_map(published).max() {
        Some(newest) if newest > installed => {
            let version = newest.map(|number| number.to_string()).join(".");
            let page = format!("{RELEASE_PAGE}{TAG_START}{version}");
            Outcome::Newer { version, page }
        }
        _ if entries.len() >= MOST_RELEASES => Outcome::Failed,
        _ => Outcome::NoNewer,
    }
}

/// Fetch the list of releases with `curl`, the ready to start tool of
/// this system. Each request takes at most 30 seconds. `None` when any
/// of them failed or the answer was too long.
pub fn fetch(mut curl: Command) -> Option<Vec<u8>> {
    // "--disable" must come first: it leaves out the user's own curl
    // settings. Only a secure connection is allowed.
    // "--fail-early" stops at the first request that fails.
    curl.args(["--disable", "--silent", "--fail", "--fail-early"])
        .args(["--proto", "=https"])
        .args(["--max-time", "30"])
        .args(["--header", "Accept: application/vnd.github+json"])
        .arg(RELEASES_API)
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

/// The first daily look comes this long after the program started or
/// the switch was turned on.
pub const FIRST_WAIT: Duration = Duration::from_secs(60);
/// The wait after a look that worked: a day.
pub const NEXT_WAIT: Duration = Duration::from_secs(24 * 60 * 60);
/// The wait after a look that failed: an hour.
pub const FAILED_WAIT: Duration = Duration::from_secs(60 * 60);

/// Decides when the daily look for a newer version is due and which of
/// its results the user has not been told yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DailyLook {
    /// When to look next; `None` while the switch is off.
    due: Option<Instant>,
    /// The version the user was told about last.
    told: Option<String>,
}

impl DailyLook {
    /// True when it is time to look at `now`. `enabled` is the state of
    /// the switch in the menu.
    pub fn is_due(&mut self, enabled: bool, now: Instant) -> bool {
        if !enabled {
            self.due = None;
            return false;
        }
        now >= *self.due.get_or_insert(now + FIRST_WAIT)
    }

    /// A look ended at `now` with `outcome`, whoever asked for it: plan
    /// the next one. Returns true when it found a version the user was
    /// not told about since the program started.
    pub fn is_news(&mut self, outcome: &Outcome, now: Instant) -> bool {
        let wait = match outcome {
            Outcome::Failed => FAILED_WAIT,
            _ => NEXT_WAIT,
        };
        self.due = self.due.map(|_| now + wait);
        let Outcome::Newer { version, .. } = outcome else {
            return false;
        };
        self.told.replace(version.clone()).as_ref() != Some(version)
    }
}
