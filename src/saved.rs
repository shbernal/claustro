//! The saved-for-later list: `$XDG_DATA_HOME/claustro/saved.json`.
//!
//! An entry keeps what is needed to resume and recognise a session after its process
//! and pane are gone. Live data is joined at display time, matched on provider and session ID.

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::live::{Key, LiveSession};
use crate::transcript::Transcript;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedEntry {
    #[serde(flatten)]
    pub key: Key,
    pub cwd: PathBuf,
    pub name: String,
    /// The transcript title when saved.
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub note: String,
    pub saved_at: Timestamp,
    pub updated_at: Timestamp,
}

impl SavedEntry {
    pub fn from_live(session: &LiveSession, note: String, now: Timestamp) -> Self {
        Self {
            key: session.key.clone(),
            cwd: session.cwd.clone(),
            name: session.name.clone(),
            title: session.title().map(str::to_owned),
            note,
            saved_at: now,
            updated_at: now,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct File {
    entries: Vec<SavedEntry>,
}

#[derive(Debug, Clone)]
pub struct Store {
    pub path: PathBuf,
    pub entries: Vec<SavedEntry>,
}

/// `$XDG_DATA_HOME/claustro`, else `~/.local/share/claustro`, on macOS too. A relative
/// `XDG_DATA_HOME` is ignored, as the spec requires. On Windows, `%APPDATA%\claustro`.
pub fn default_dir() -> PathBuf {
    #[cfg(windows)]
    let base = dirs::data_dir();
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join(".local").join("share")));
    base.unwrap_or_default().join("claustro")
}

/// Moves `saved.json` from `legacy` into `dir` when `dir` has none. Returns the path it
/// was moved from.
pub fn adopt(legacy: &Path, dir: &Path) -> anyhow::Result<Option<PathBuf>> {
    let (old, new) = (legacy.join("saved.json"), dir.join("saved.json"));
    if new.exists() || !old.is_file() {
        return Ok(None);
    }
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    // A rename cannot cross filesystems; a copy can.
    if std::fs::rename(&old, &new).is_err() {
        std::fs::copy(&old, &new)
            .with_context(|| format!("moving {} to {}", old.display(), new.display()))?;
        std::fs::remove_file(&old).with_context(|| format!("removing {}", old.display()))?;
    }
    let _ = std::fs::remove_dir(legacy);
    Ok(Some(old))
}

/// Where macOS builds kept the saved list before it followed XDG.
pub fn legacy_dir() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let home = std::env::home_dir()?;
    Some(home.join("Library/Application Support/claustro"))
}

impl Store {
    /// A missing file is an empty store; one that does not parse is an error, so it is
    /// never overwritten.
    pub fn load(dir: &Path) -> anyhow::Result<Self> {
        let path = dir.join("saved.json");
        let entries = match std::fs::read_to_string(&path) {
            Ok(text) => {
                serde_json::from_str::<File>(&text)
                    .with_context(|| format!("{} does not parse; fix or move it", path.display()))?
                    .entries
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => {
                return Err(error).with_context(|| format!("reading {}", path.display()));
            }
        };
        Ok(Self { path, entries })
    }

    /// Writes a temp file next to the store and renames it over.
    pub fn write(&self) -> anyhow::Result<()> {
        let dir = self.path.parent().context("store path has no parent")?;
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        let tmp = dir.join(format!(".saved.json.{}.tmp", std::process::id()));
        let json = serde_json::to_string_pretty(&File {
            entries: self.entries.clone(),
        })?;
        let result = (|| {
            let mut file = std::fs::File::create(&tmp)?;
            file.write_all(json.as_bytes())?;
            file.write_all(b"\n")?;
            file.sync_all()?;
            std::fs::rename(&tmp, &self.path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result.with_context(|| format!("writing {}", self.path.display()))
    }

    pub fn get(&self, key: &Key) -> Option<&SavedEntry> {
        self.entries.iter().find(|e| &e.key == key)
    }

    /// Saves a live session, or updates the entry when it is already saved. `note: None`
    /// keeps an existing note.
    pub fn save(&mut self, session: &LiveSession, note: Option<String>, now: Timestamp) {
        match self.entries.iter_mut().find(|e| e.key == session.key) {
            Some(entry) => {
                entry.cwd = session.cwd.clone();
                entry.name = session.name.clone();
                if let Some(title) = session.title() {
                    entry.title = Some(title.to_owned());
                }
                if let Some(note) = note {
                    entry.note = note;
                }
                entry.updated_at = now;
            }
            None => self.entries.push(SavedEntry::from_live(
                session,
                note.unwrap_or_default(),
                now,
            )),
        }
    }

    /// Claude Code derives a new name for each process of a session, so a saved session
    /// that runs again takes its current name. True when an entry changed.
    pub fn follow_names(&mut self, live: &[LiveSession]) -> bool {
        let mut changed = false;
        for entry in &mut self.entries {
            if let Some(session) = live.iter().find(|s| s.key == entry.key)
                && session.name != entry.name
            {
                entry.name = session.name.clone();
                changed = true;
            }
        }
        changed
    }

    pub fn set_note(&mut self, key: &Key, note: String, now: Timestamp) -> bool {
        match self.entries.iter_mut().find(|e| &e.key == key) {
            Some(entry) => {
                entry.note = note;
                entry.updated_at = now;
                true
            }
            None => false,
        }
    }

    pub fn unsave(&mut self, key: &Key) -> Option<SavedEntry> {
        let index = self.entries.iter().position(|e| &e.key == key)?;
        Some(self.entries.remove(index))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// The session is in `claude agents`.
    Running,
    Unknown,
    /// Not running, transcript present: resumable.
    Parked,
    /// Transcript missing: can only be unsaved.
    Gone,
}

impl State {
    /// The word shown to the user; the same as the JSON value.
    pub fn label(self) -> &'static str {
        match self {
            State::Running => "running",
            State::Unknown => "unknown",
            State::Parked => "parked",
            State::Gone => "gone",
        }
    }
}

/// Marks a saved session in a list of running ones.
pub const SAVED_MARK: &str = "★";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedView {
    #[serde(flatten)]
    pub entry: SavedEntry,
    pub state: State,
    pub live: Option<LiveSession>,
    pub transcript: Option<Transcript>,
}

/// Joins entries with live sessions; `transcript` looks one up for entries not running.
/// Most recently saved or edited first.
pub fn views(
    entries: &[SavedEntry],
    live: &[LiveSession],
    failures: &[(crate::live::Provider, String)],
    transcript: impl Fn(&Key) -> Option<Transcript>,
) -> Vec<SavedView> {
    let mut views: Vec<SavedView> = entries
        .iter()
        .map(|entry| {
            let unavailable = failures.iter().any(|(p, _)| *p == entry.key.provider);
            let session = live.iter().find(|s| !unavailable && s.key == entry.key);
            let transcript = match session {
                Some(session) => session.transcript.clone(),
                None => transcript(&entry.key),
            };
            let state = match (session, &transcript) {
                _ if unavailable => State::Unknown,
                (Some(_), _) => State::Running,
                (None, Some(_)) => State::Parked,
                (None, None) => State::Gone,
            };
            let mut entry = entry.clone();
            if state == State::Parked
                && entry.key.provider == crate::live::Provider::Codex
                && let Some(title) = transcript.as_ref().and_then(|t| t.title.as_ref())
            {
                entry.name.clone_from(title);
                entry.title = Some(title.clone());
            }
            SavedView {
                entry,
                state,
                live: session.cloned(),
                transcript,
            }
        })
        .collect();
    views.sort_by_key(|v| std::cmp::Reverse(v.entry.updated_at));
    views
}

/// Something a session can be picked by.
pub struct Candidate<'a> {
    pub key: &'a Key,
    pub name: &'a str,
    pub pid: Option<u32>,
}

/// Picks one candidate by exact session id, pid, exact name or unique id prefix, in that
/// order. Returns its index.
pub fn resolve(query: &str, candidates: &[Candidate]) -> anyhow::Result<usize> {
    let (provider, query) = match query.split_once(':') {
        Some((p @ ("claude" | "codex" | "grok"), q)) => (Some(p), q),
        _ => (None, query),
    };
    let pick = |matches: Vec<usize>, what: &str| -> anyhow::Result<Option<usize>> {
        match matches.as_slice() {
            [] => Ok(None),
            [one] => Ok(Some(*one)),
            many => {
                let list: Vec<String> = many
                    .iter()
                    .map(|&i| {
                        format!(
                            "  {}:{}  {}",
                            candidates[i].key.provider.label(),
                            candidates[i].key.session_id,
                            candidates[i].name
                        )
                    })
                    .collect();
                bail!("{what} {query:?} is ambiguous:\n{}", list.join("\n"))
            }
        }
    };
    let find = |f: &dyn Fn(&Candidate) -> bool| -> Vec<usize> {
        (0..candidates.len())
            .filter(|&i| {
                provider.is_none_or(|p| candidates[i].key.provider.label() == p)
                    && f(&candidates[i])
            })
            .collect()
    };
    let pid: Option<u32> = query.parse().ok();
    if let Some(i) = pick(find(&|c| c.key.session_id == query), "session id")? {
        return Ok(i);
    }
    if let Some(i) = pick(find(&|c| pid.is_some() && c.pid == pid), "pid")? {
        return Ok(i);
    }
    if let Some(i) = pick(find(&|c| c.name == query), "name")? {
        return Ok(i);
    }
    if !query.is_empty()
        && let Some(i) = pick(find(&|c| c.key.session_id.starts_with(query)), "id prefix")?
    {
        return Ok(i);
    }
    bail!("no session matches {query:?}")
}
