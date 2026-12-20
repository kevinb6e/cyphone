//! What went wrong, kept.
//!
//! Every failure the shell puts in front of the user is recorded here as it is
//! shown: the moment, the table key the shell named it with when it could name
//! one, and the text the layer below produced. Nothing the user was not shown
//! is recorded — this is not a debug trace, it is the answer to "it didn't
//! work" twenty seconds after the banner carrying it has gone (design.md,
//! Decision 1).
//!
//! The file lives beside the account and is rewritten whole on every append.
//! The list is bounded, so the file is tens of kilobytes; a reader that knows
//! about partial lines would be more code than the write is (Decision 3).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::model::UiError;

/// How many entries are kept: roughly the last few days of a phone that is
/// misbehaving. When it is full the oldest goes, never the newest.
pub const CAP: usize = 200;

pub const FILE: &str = "journal.json";

/// One thing that happened, as it happened.
///
/// Two shapes, because the journal holds two kinds of thing and they carry
/// different facts — a failure has a phrase and someone else's text, a call has
/// a peer and numbers. Both store *keys and values*, never a rendered sentence:
/// what the section shows is looked up when it is drawn, so an entry recorded
/// while the app was French reads in English afterwards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Entry {
    /// Something the user was shown as a failure.
    Failure {
        at: String,
        code: Option<String>,
        detail: Option<String>,
    },
    /// A call that connected and is over. `at` is when it ended, which is the
    /// moment it became worth recording: a call still in progress has no
    /// duration and no final counters.
    Call {
        at: String,
        peer: String,
        /// `incoming` or `outgoing`, in the same words the history uses.
        direction: String,
        /// How long the media was up.
        seconds: Option<i64>,
        /// The codec that was in use at the last reading.
        codec: Option<String>,
        /// Whether the media was encrypted at the last reading.
        secure: bool,
    },
}

impl Entry {
    /// A failure, or `None` when there is nothing to say — one with neither a
    /// phrase nor a detail is not an entry.
    pub fn failure(code: Option<String>, detail: Option<String>) -> Option<Self> {
        if code.is_none() && detail.is_none() {
            return None;
        }
        Some(Self::Failure {
            at: stamp(),
            code,
            detail,
        })
    }

    /// A call that connected and is over.
    pub fn call(
        peer: String,
        direction: String,
        seconds: Option<i64>,
        codec: Option<String>,
        secure: bool,
    ) -> Self {
        Self::Call {
            at: stamp(),
            peer,
            direction,
            seconds,
            codec,
            secure,
        }
    }
}

/// ISO 8601 UTC, the same stamp the rest of the app writes.
fn stamp() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// The journal, and the file it lives in.
pub struct Journal {
    dir: PathBuf,
    entries: Mutex<Vec<Entry>>,
}

impl Journal {
    /// Open at start. A file that cannot be read leaves an empty journal rather
    /// than failing the app: the section shows what it has, and the reason is
    /// on stderr — the same rule the database already follows.
    pub fn open(dir: &Path) -> Self {
        let entries = read(dir).unwrap_or_else(|e| {
            eprintln!("[journal] cannot read {}: {e}", dir.join(FILE).display());
            Vec::new()
        });
        Self {
            dir: dir.to_path_buf(),
            entries: Mutex::new(entries),
        }
    }

    /// Record one failure, dropping the oldest if the journal has filled.
    pub fn record(&self, entry: Entry) {
        let Ok(mut entries) = self.entries.lock() else {
            return;
        };
        entries.push(entry);
        let overflow = entries.len().saturating_sub(CAP);
        if overflow > 0 {
            entries.drain(..overflow);
        }
        // A journal that cannot be written is never fatal: the entry is still
        // in memory and the section still shows it.
        if let Err(e) = write(&self.dir, &entries) {
            eprintln!("[journal] cannot write: {e}");
        }
    }

    /// Record a failure on its way to the window, and hand it back untouched.
    ///
    /// Written so the call site reads as `map_err(|e| journal.note(e))`: the
    /// journal is a side effect of telling the user, never a second path that
    /// could disagree with what the window was told.
    pub fn note(&self, err: UiError) -> UiError {
        if let Some(entry) = Entry::failure(err.code.clone(), err.detail.clone()) {
            self.record(entry);
        }
        err
    }

    /// Newest first — the order the section draws them in.
    pub fn entries(&self) -> Vec<Entry> {
        self.entries
            .lock()
            .map(|e| e.iter().rev().cloned().collect())
            .unwrap_or_default()
    }

    /// Empty it, in memory and on disk, so the entries do not come back on the
    /// next start.
    pub fn clear(&self) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.clear();
        }
        if let Err(e) = write(&self.dir, &[]) {
            eprintln!("[journal] cannot write: {e}");
        }
    }
}

fn read(dir: &Path) -> Result<Vec<Entry>, String> {
    let path = dir.join(FILE);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{e}")),
    };
    serde_json::from_str(&text).map_err(|e| format!("cannot parse {FILE}: {e}"))
}

fn write(dir: &Path, entries: &[Entry]) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("cannot create config dir: {e}"))?;
    let json =
        serde_json::to_string_pretty(entries).map_err(|e| format!("cannot serialize: {e}"))?;
    fs::write(dir.join(FILE), json).map_err(|e| format!("cannot write {FILE}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("softphone-journal-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn failure(code: &str) -> Entry {
        Entry::failure(Some(code.into()), Some("engine said so".into())).unwrap()
    }

    /// The code a failure carries, or `None` for a call — which is what most
    /// of these tests are about.
    fn code_of(entry: &Entry) -> Option<String> {
        match entry {
            Entry::Failure { code, .. } => code.clone(),
            Entry::Call { .. } => None,
        }
    }

    /// A failure with nothing to say is not an entry — an empty line in the
    /// section would be worse than not recording it.
    #[test]
    fn a_failure_with_nothing_in_it_is_not_recorded() {
        assert_eq!(Entry::failure(None, None), None);
        assert!(Entry::failure(Some("error.password".into()), None).is_some());
        assert!(Entry::failure(None, Some("database is locked".into())).is_some());
    }

    #[test]
    fn a_failure_is_stamped_and_keeps_its_code() {
        match failure("error.password") {
            Entry::Failure { at, code, detail } => {
                assert!(at.ends_with('Z'), "stamp must be UTC: {at}");
                assert_eq!(at.len(), 20, "ISO 8601 to the second: {at}");
                assert_eq!(code.as_deref(), Some("error.password"));
                assert_eq!(detail.as_deref(), Some("engine said so"));
            }
            Entry::Call { .. } => panic!("that was a failure"),
        }
    }

    /// A call entry holds the numbers and the names, never a sentence: the
    /// wording is the window's, looked up when the section is drawn.
    #[test]
    fn a_call_entry_round_trips_through_the_file() {
        let dir = temp_dir("call");
        {
            let j = Journal::open(&dir);
            j.record(Entry::call(
                "sip:600@pbx.example.com".into(),
                "outgoing".into(),
                Some(102),
                Some("opus/48000/2".into()),
                true,
            ));
        }
        let entries = Journal::open(&dir).entries();
        assert_eq!(entries.len(), 1);
        match &entries[0] {
            Entry::Call {
                peer,
                direction,
                seconds,
                codec,
                secure,
                ..
            } => {
                assert_eq!(peer, "sip:600@pbx.example.com");
                assert_eq!(direction, "outgoing");
                assert_eq!(*seconds, Some(102));
                assert_eq!(codec.as_deref(), Some("opus/48000/2"));
                assert!(secure);
            }
            Entry::Failure { .. } => panic!("that was a call"),
        }
    }

    /// Newest first, because that is the order the section draws, and the
    /// order that makes the last thing that broke the first thing read.
    #[test]
    fn entries_come_back_newest_first() {
        let dir = temp_dir("order");
        let j = Journal::open(&dir);
        for code in ["a", "b", "c"] {
            j.record(failure(code));
        }
        let codes: Vec<_> = j.entries().iter().filter_map(code_of).collect();
        assert_eq!(codes, ["c", "b", "a"]);
    }

    /// The bound is on the old end: a full journal drops the oldest rather than
    /// refusing the newest, because the newest is the one being reported.
    #[test]
    fn a_full_journal_drops_the_oldest() {
        let dir = temp_dir("cap");
        let j = Journal::open(&dir);
        for i in 0..CAP + 5 {
            j.record(failure(&format!("error.{i}")));
        }
        let entries = j.entries();
        assert_eq!(entries.len(), CAP);
        assert_eq!(
            code_of(&entries[0]).as_deref(),
            Some(&*format!("error.{}", CAP + 4))
        );
        assert_eq!(code_of(&entries[CAP - 1]).as_deref(), Some("error.5"));
    }

    #[test]
    fn the_journal_survives_a_restart() {
        let dir = temp_dir("restart");
        {
            let j = Journal::open(&dir);
            j.record(failure("error.accountRefused"));
        }
        let entries = Journal::open(&dir).entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(
            code_of(&entries[0]).as_deref(),
            Some("error.accountRefused")
        );
    }

    #[test]
    fn clearing_empties_the_file_too() {
        let dir = temp_dir("clear");
        let j = Journal::open(&dir);
        j.record(failure("error.password"));
        j.clear();
        assert!(j.entries().is_empty());
        assert!(
            Journal::open(&dir).entries().is_empty(),
            "a cleared journal must not come back on the next start"
        );
    }

    /// A file that cannot be read is an empty journal, not a failure: the app
    /// still starts and still calls.
    #[test]
    fn an_unreadable_file_is_an_empty_journal() {
        let dir = temp_dir("broken");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(FILE), "{ not json").unwrap();
        let j = Journal::open(&dir);
        assert!(j.entries().is_empty());
        // And it is still usable afterwards.
        j.record(failure("error.password"));
        assert_eq!(j.entries().len(), 1);
    }
}
