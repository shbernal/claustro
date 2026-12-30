//! Read-only Grok Build session registry and chat history.
use crate::live::LiveSession;
use crate::transcript::{ANSWER_CHARS, Cache, ReverseLines, Transcript, truncate};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Debug, Clone)]
pub(crate) struct Reader {
    home: PathBuf,
    cache: Arc<Cache>,
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            home: std::env::var_os("GROK_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(".grok")),
            cache: Default::default(),
        }
    }
}

#[derive(Deserialize)]
struct Summary {
    info: Info,
    title: Option<String>,
    generated_title: Option<String>,
    session_summary: Option<String>,
}
#[derive(Deserialize)]
struct Info {
    id: String,
    cwd: PathBuf,
}

impl Reader {
    // Look up the UUID across project directories without reconstructing the encoded cwd.
    fn directory(&self, id: &str) -> Result<Option<PathBuf>> {
        ensure!(crate::valid_id(id), "Invalid Grok session ID");
        let mut found = None;
        for project in fs::read_dir(self.home.join("sessions"))? {
            let project = project?;
            if !project.file_type()?.is_dir() {
                continue;
            }
            let dir = project.path().join(id);
            if dir.try_exists()? {
                ensure!(found.is_none(), "Ambiguous Grok session ID");
                found = Some(dir);
            }
        }
        Ok(found)
    }

    fn read(&self, dir: &Path, id: &str, cwd: Option<&Path>) -> Option<Transcript> {
        let summary: Summary =
            serde_json::from_slice(&fs::read(dir.join("summary.json")).ok()?).ok()?;
        if summary.info.id != id || cwd.is_some_and(|p| p != summary.info.cwd) {
            return None;
        }
        let path = dir.join("chat_history.jsonl");
        if !path.is_file() || fs::File::open(&path).is_err() {
            return None;
        }
        let mut transcript = self.cache.cached(&path, chat);
        transcript.title = summary
            .title
            .or(summary.generated_title)
            .or(summary.session_summary);
        Some(transcript)
    }

    pub fn summary(&self, id: &str) -> Option<Transcript> {
        self.read(&self.directory(id).ok()??, id, None)
    }

    pub fn check_parked(&self, id: &str) -> Result<()> {
        self.summary(id)
            .context("Grok transcript missing or inaccessible")?;
        #[cfg(target_os = "linux")]
        {
            self.ensure_inactive(Path::new("/proc"), id)
        }
        #[cfg(not(target_os = "linux"))]
        anyhow::bail!("Grok discovery requires Linux")
    }

    pub fn verify(&self, id: &str, pid: u32, ticks: u64) -> Result<()> {
        ensure!(
            self.discover()?.iter().any(|r| r.pid == pid
                && r.key.session_id == id
                && r.writer
                    .is_some_and(|w| w.exclusive && w.start_ticks == ticks)),
            "Grok session ownership changed"
        );
        Ok(())
    }

    pub fn discover(&self) -> Result<Vec<LiveSession>> {
        #[cfg(target_os = "linux")]
        {
            self.scan(Path::new("/proc"))
                .context("Reading Grok active sessions")
        }
        #[cfg(not(target_os = "linux"))]
        {
            if self.home.join("active_sessions.json").exists() {
                anyhow::bail!("Grok discovery requires Linux")
            }
            Ok(vec![])
        }
    }
}

fn chat(path: &Path) -> Transcript {
    let mut t = Transcript {
        path: path.into(),
        ..Default::default()
    };
    let Ok(mut file) = fs::File::open(path) else {
        return t;
    };
    t.modified_at = file
        .metadata()
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|m| m.try_into().ok());
    for line in ReverseLines::new(&mut file) {
        let Ok(record) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        match record["type"].as_str() {
            Some("assistant")
                if t.last_answer.is_none()
                    && record["tool_calls"].as_array().is_none_or(Vec::is_empty) =>
            {
                t.last_answer = record["content"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| truncate(s, ANSWER_CHARS));
            }
            Some("user") if t.last_prompt.is_none() && record["synthetic_reason"].is_null() => {
                t.last_prompt = record["content"].as_array().and_then(|blocks| {
                    blocks.iter().find_map(|b| {
                        let text = b["text"].as_str()?.trim();
                        Some(
                            text.strip_prefix("<user_query>")?
                                .strip_suffix("</user_query>")?
                                .trim()
                                .to_owned(),
                        )
                    })
                });
            }
            _ => (),
        }
        if t.last_prompt.is_some() && t.last_answer.is_some() {
            break;
        }
    }
    t
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::live::{self, Key, Kind, Provider, Status, Writer};
    use jiff::Timestamp;

    #[derive(Deserialize)]
    struct Active {
        session_id: String,
        pid: u32,
        pid_start: u64,
        cwd: PathBuf,
        opened_at: Timestamp,
    }

    fn status(path: &Path) -> Status {
        let Ok(mut file) = fs::File::open(path) else {
            return Status::Unknown;
        };
        for line in ReverseLines::new(&mut file) {
            if !line.contains("\"turn_") {
                continue;
            }
            let Ok(event) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            match event["type"].as_str() {
                Some("turn_started") => return Status::Busy,
                Some("turn_ended") => return Status::Idle,
                _ => (),
            }
        }
        Status::Unknown
    }

    // A registry entry can outlive its process. Require the exact event log open for writing.
    fn owns_log(proc: &Path, log: &Path) -> Result<bool> {
        for entry in fs::read_dir(proc.join("fd"))? {
            let entry = entry?;
            if fs::read_link(entry.path()).ok().as_deref() != Some(log) {
                continue;
            }
            let info = fs::read_to_string(proc.join("fdinfo").join(entry.file_name()))?;
            if info
                .lines()
                .filter_map(|s| s.strip_prefix("flags:"))
                .any(|s| {
                    u32::from_str_radix(s.trim(), 8).is_ok_and(|flags| matches!(flags & 3, 1 | 2))
                })
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    impl Reader {
        fn registry(&self) -> Result<Vec<Active>> {
            let bytes = match fs::read(self.home.join("active_sessions.json")) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
                result => result?,
            };
            Ok(serde_json::from_slice(&bytes)?)
        }

        // Headless runs are hidden from Live but can still own the saved session.
        pub(super) fn ensure_inactive(&self, proc: &Path, id: &str) -> Result<()> {
            let log = self
                .directory(id)?
                .context("missing session")?
                .join("events.jsonl");
            for entry in self.registry()?.iter().filter(|a| a.session_id == id) {
                let process = proc.join(entry.pid.to_string());
                ensure!(
                    !process.try_exists()? || !owns_log(&process, &log)?,
                    "Grok session already running"
                );
            }
            Ok(())
        }

        pub(super) fn scan(&self, proc: &Path) -> Result<Vec<LiveSession>> {
            let entries = self.registry()?;
            let mut rows = vec![];
            for a in &entries {
                let process = proc.join(a.pid.to_string());
                if a.pid <= 1 || a.pid_start == 0 || !process.try_exists()? {
                    continue;
                }
                if live::terminal_start(&process)? != Some(a.pid_start)
                    || fs::read_link(process.join("exe"))?.file_name() != Some("grok".as_ref())
                {
                    continue;
                }
                let cmd = fs::read(process.join("cmdline"))?;
                if cmd.split(|b| *b == 0).skip(1).any(|arg| {
                    matches!(
                        arg.split(|b| *b == b'=').next(),
                        Some(b"-p" | b"--single" | b"agent" | b"--prompt-file" | b"--prompt-json")
                    )
                }) {
                    continue;
                }
                let id = &a.session_id;
                let dir = self.directory(id)?;
                let log = dir.as_ref().map(|d| d.join("events.jsonl"));
                let transcript = dir.as_ref().and_then(|d| self.read(d, id, Some(&a.cwd)));
                let exclusive = entries
                    .iter()
                    .filter(|e| e.pid == a.pid || e.session_id == *id)
                    .count()
                    == 1
                    && transcript.is_some()
                    && match &log {
                        Some(path) => owns_log(&process, path)?,
                        None => false,
                    };
                if live::terminal_start(&process)? != Some(a.pid_start) {
                    continue;
                }
                rows.push(LiveSession {
                    key: Key {
                        provider: Provider::Grok,
                        session_id: id.clone(),
                    },
                    name: format!("grok-{}", &id[..8]),
                    pid: a.pid,
                    writer: Some(Writer {
                        start_ticks: a.pid_start,
                        exclusive,
                    }),
                    cwd: a.cwd.clone(),
                    kind: Kind::Interactive,
                    started_at: a.opened_at,
                    active_at: transcript
                        .as_ref()
                        .and_then(|t| t.modified_at)
                        .unwrap_or(a.opened_at)
                        .max(a.opened_at),
                    status: log.as_deref().map(status).unwrap_or(Status::Unknown),
                    transcript,
                    version: None,
                    host: None,
                    pane: None,
                });
            }
            Ok(rows)
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn registry_requires_live_process_and_park_requires_unique_writer() -> Result<()> {
    use crate::live::Status;
    use serde_json::json;
    use std::os::unix::fs::symlink;
    let home = std::env::temp_dir().join(format!(
        "claustro-grok-{}",
        jiff::Timestamp::now().as_nanosecond()
    ));
    let reader = Reader {
        home: home.clone(),
        cache: Default::default(),
    };
    let id = "11111111-2222-3333-4444-555555555555";
    let dir = home.join("sessions/%2Fproject").join(id);
    fs::create_dir_all(&dir)?;
    let registry = home.join("active_sessions.json");
    let entry = json!({"pid":42,"pid_start":91,"session_id":id,"cwd":"/project","opened_at":"2026-01-01T00:00:00Z"});
    fs::write(&registry, json!([entry]).to_string())?;
    fs::write(
        dir.join("summary.json"),
        json!({"info":{"id":id,"cwd":"/project"},"generated_title":"Example"}).to_string(),
    )?;
    fs::write(
        dir.join("chat_history.jsonl"),
        r#"{"type":"assistant","content":"Answer"}
{"type":"user","content":[{"type":"text","text":"<user_query>\nQuestion\n</user_query>"}]}
{"type":"user","synthetic_reason":"context","content":[{"text":"<user_query>ignore</user_query>"}]}
{"type":"assistant","content":"Working","tool_calls":[{}]}
{"partial"
"#,
    )?;
    let log = dir.join("events.jsonl");
    fs::write(&log, "{\"type\":\"turn_started\"}\n")?;
    let proc = home.join("proc");
    assert!(reader.scan(&proc)?.is_empty());
    let pid = proc.join("42");
    fs::create_dir_all(pid.join("fd"))?;
    fs::create_dir_all(pid.join("fdinfo"))?;
    symlink("/bin/grok", pid.join("exe"))?;
    symlink(&log, pid.join("fd/3"))?;
    fs::write(pid.join("fdinfo/3"), "flags:\t0100001\n")?;
    fs::write(pid.join("cmdline"), b"grok\0")?;
    let stat = |ticks| {
        fs::write(
            pid.join("stat"),
            format!("42 (grok) S 1 2 3 4 {}{ticks}", "0 ".repeat(14)),
        )
    };
    stat(90)?;
    assert!(reader.scan(&proc)?.is_empty());
    stat(91)?;
    let rows = reader.scan(&proc)?;
    let row = &rows[0];
    assert!(row.writer.unwrap().exclusive);
    assert_eq!(row.status, Status::Busy);
    assert_eq!(row.title(), Some("Example"));
    let t = row.transcript.as_ref().unwrap();
    assert_eq!(t.last_prompt.as_deref(), Some("Question"));
    assert_eq!(t.last_answer.as_deref(), Some("Answer"));
    fs::write(&log, "{\"type\":\"turn_ended\"}\n")?;
    fs::write(&registry, json!([entry, entry]).to_string())?;
    let rows = reader.scan(&proc)?;
    assert_eq!(rows[0].status, Status::Idle);
    assert!(!rows[0].writer.unwrap().exclusive);
    fs::write(&registry, json!([entry]).to_string())?;
    fs::write(pid.join("cmdline"), b"grok\0-p\0")?;
    assert!(reader.scan(&proc)?.is_empty());
    assert!(reader.ensure_inactive(&proc, id).is_err());
    fs::write(pid.join("cmdline"), b"grok\0")?;
    fs::write(pid.join("fdinfo/3"), "flags:\t0100000\n")?;
    assert!(!reader.scan(&proc)?[0].writer.unwrap().exclusive);
    fs::write(&registry, "[]")?;
    reader.ensure_inactive(&proc, id)?;
    assert!(reader.summary(id).is_some());
    assert!(reader.summary("../bad").is_none());
    fs::remove_dir_all(home)?;
    Ok(())
}
