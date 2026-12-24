//! Summary of a Claude Code transcript (`~/.claude/projects/<slug>/<sessionId>.jsonl`), read from the end.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

/// Longest answer excerpt kept, in characters.
pub const ANSWER_CHARS: usize = 6000;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    #[serde(skip)]
    pub turn: Option<crate::live::Status>,
    pub path: PathBuf,
    pub title: Option<String>,
    pub last_prompt: Option<String>,
    pub last_answer: Option<String>,
    pub modified_at: Option<Timestamp>,
}

/// Finds `<projects>/*/<session_id>.jsonl`.
pub fn find(projects: &Path, session_id: &str) -> Option<PathBuf> {
    let file = format!("{session_id}.jsonl");
    std::fs::read_dir(projects)
        .ok()?
        .flatten()
        .map(|dir| dir.path().join(&file))
        .find(|path| path.is_file())
}

/// Reads the summary; an unreadable file yields empty fields.
pub fn read(path: &Path) -> Transcript {
    let mut transcript = Transcript {
        path: path.to_owned(),
        modified_at: std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|time| Timestamp::try_from(time).ok()),
        ..Transcript::default()
    };
    let Ok(mut file) = File::open(path) else {
        return transcript;
    };
    for line in ReverseLines::new(&mut file) {
        summarize(&mut transcript, &line);
        if transcript.title.is_some()
            && transcript.last_prompt.is_some()
            && transcript.last_answer.is_some()
        {
            break;
        }
    }
    transcript
}

/// Summaries keyed by path, reused while the file's size and mtime are unchanged.
#[derive(Debug, Default)]
pub struct Cache {
    entries: Mutex<std::collections::HashMap<PathBuf, (u64, SystemTime, Transcript)>>,
}

impl Cache {
    pub fn read(&self, path: &Path) -> Transcript {
        self.cached(path, read)
    }
    pub(crate) fn cached(
        &self,
        path: &Path,
        reader: impl FnOnce(&Path) -> Transcript,
    ) -> Transcript {
        let stamp = std::fs::metadata(path)
            .ok()
            .and_then(|meta| Some((meta.len(), meta.modified().ok()?)));
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((len, modified)) = stamp
            && let Some((cached_len, cached_modified, transcript)) = entries.get(path)
            && (*cached_len, *cached_modified) == (len, modified)
        {
            return transcript.clone();
        }
        let transcript = reader(path);
        if let Some((len, modified)) = stamp {
            entries.insert(path.to_owned(), (len, modified, transcript.clone()));
        }
        transcript
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    #[serde(rename = "type")]
    kind: String,
    ai_title: Option<String>,
    last_prompt: Option<String>,
    #[serde(default)]
    is_sidechain: bool,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    #[serde(default)]
    content: serde_json::Value,
}

/// Fills the fields still missing from one record, walking backwards.
fn summarize(transcript: &mut Transcript, line: &str) {
    // Cheap prefilter: most records are tool output.
    if !(line.contains("\"ai-title\"")
        || line.contains("\"last-prompt\"")
        || line.contains("\"assistant\""))
    {
        return;
    }
    let Ok(record) = serde_json::from_str::<Record>(line) else {
        return;
    };
    match record.kind.as_str() {
        "ai-title" if transcript.title.is_none() => transcript.title = record.ai_title,
        "last-prompt" if transcript.last_prompt.is_none() => {
            transcript.last_prompt = record.last_prompt;
        }
        "assistant" if transcript.last_answer.is_none() && !record.is_sidechain => {
            let text = record
                .message
                .map(|m| text_of(&m.content))
                .unwrap_or_default();
            if !text.trim().is_empty() {
                transcript.last_answer = Some(truncate(text.trim(), ANSWER_CHARS));
            }
        }
        _ => {}
    }
}

fn text_of(content: &serde_json::Value) -> String {
    match content {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Array(blocks) => blocks
            .iter()
            .filter(|block| block["type"] == "text")
            .filter_map(|block| block["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n\n"),
        _ => String::new(),
    }
}

pub fn truncate(text: &str, chars: usize) -> String {
    match text.char_indices().nth(chars) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// Lines of a file from last to first, read in chunks.
pub(crate) struct ReverseLines<'a> {
    file: &'a mut File,
    pos: u64,
    /// Bytes not yet split into lines; starts at `pos`.
    pending: Vec<u8>,
    done: bool,
}

impl<'a> ReverseLines<'a> {
    const CHUNK: u64 = 256 * 1024;

    pub(crate) fn new(file: &'a mut File) -> Self {
        let pos = file.seek(SeekFrom::End(0)).unwrap_or(0);
        Self {
            file,
            pos,
            pending: Vec::new(),
            done: false,
        }
    }
}

impl Iterator for ReverseLines<'_> {
    type Item = String;

    fn next(&mut self) -> Option<String> {
        loop {
            if self.done {
                return None;
            }
            if let Some(newline) = self.pending.iter().rposition(|&b| b == b'\n') {
                let line = self.pending.split_off(newline + 1);
                self.pending.truncate(newline);
                if line.is_empty() {
                    continue;
                }
                return Some(String::from_utf8_lossy(&line).into_owned());
            }
            if self.pos == 0 {
                self.done = true;
                let line = std::mem::take(&mut self.pending);
                return (!line.is_empty()).then(|| String::from_utf8_lossy(&line).into_owned());
            }
            let start = self.pos.saturating_sub(Self::CHUNK);
            let mut chunk = vec![0; (self.pos - start) as usize];
            if self.file.seek(SeekFrom::Start(start)).is_err()
                || self.file.read_exact(&mut chunk).is_err()
            {
                self.done = true;
                return None;
            }
            chunk.append(&mut self.pending);
            self.pending = chunk;
            self.pos = start;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverse_lines_cross_chunks() {
        let dir = std::env::temp_dir().join(format!("claustro-rl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.txt");
        let lines: Vec<String> = (0..50_000).map(|i| format!("line {i}")).collect();
        std::fs::write(&path, lines.join("\n") + "\n").unwrap();
        let mut file = File::open(&path).unwrap();
        let read: Vec<String> = ReverseLines::new(&mut file).collect();
        let expected: Vec<String> = lines.into_iter().rev().collect();
        assert_eq!(read, expected);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn truncates_on_char_boundary() {
        assert_eq!(truncate("héllo", 2), "hé…");
        assert_eq!(truncate("hi", 2), "hi");
    }
}
