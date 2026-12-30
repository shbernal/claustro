//! Read-only Codex thread discovery.
#[cfg(target_os = "linux")]
use anyhow::Context;
use anyhow::{Result, bail};
use jiff::Timestamp;
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

pub fn home() -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(".codex"))
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Metadata {
    pub id: String,
    pub cwd: PathBuf,
    pub timestamp: Timestamp,
    pub cli_version: Option<String>,
    source: serde_json::Value,
    originator: String,
    thread_source: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Thread {
    pub pid: u32,
    pub start_ticks: u64,
    pub exclusive: bool,
    pub path: PathBuf,
    pub meta: Metadata,
}

impl Metadata {
    fn interactive(&self) -> bool {
        self.source == "cli"
            && self.originator == "codex-tui"
            && self.thread_source.as_ref().is_none_or(|s| s == "user")
    }
}

pub use crate::valid_id;

pub fn metadata(path: &Path, id: &str) -> Result<Metadata> {
    use std::io::{BufRead, BufReader};
    #[derive(Deserialize)]
    struct Header {
        r#type: String,
        payload: Metadata,
    }
    let mut line = String::new();
    BufReader::new(fs::File::open(path)?).read_line(&mut line)?;
    let Header { r#type, payload } = serde_json::from_str(&line)?;
    if r#type != "session_meta" || payload.id != id {
        bail!("mismatched Codex rollout")
    }
    Ok(payload)
}

pub fn rollouts(home: &Path) -> Result<std::collections::HashMap<String, PathBuf>> {
    let mut paths = std::collections::HashMap::new();
    let mut dirs = vec![home.join("sessions")];
    for depth in 0..=3 {
        for dir in std::mem::take(&mut dirs) {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let kind = entry.file_type()?;
                if depth < 3 && kind.is_dir() {
                    dirs.push(entry.path())
                } else if depth == 3 && kind.is_file() {
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    if name.starts_with("rollout-")
                        && let Some(base) = name.strip_suffix(".jsonl")
                        && let Some(id) = base.get(base.len().saturating_sub(36)..)
                        && valid_id(id)
                        && paths.insert(id.to_owned(), entry.path()).is_some()
                    {
                        bail!("duplicate Codex rollout for {id}")
                    }
                }
            }
        }
    }
    Ok(paths)
}

#[derive(Debug, Default)]
struct Index {
    paths: std::collections::HashMap<String, PathBuf>,
    scanned: Option<std::time::Instant>,
    names: std::collections::HashMap<String, String>,
    names_stamp: Option<(u64, std::time::SystemTime)>,
}

#[derive(Debug)]
pub struct Reader {
    pub home: PathBuf,
    index: std::sync::Mutex<Index>,
    cache: crate::transcript::Cache,
}

impl Reader {
    pub fn new(home: PathBuf) -> Self {
        Self {
            home,
            index: Default::default(),
            cache: Default::default(),
        }
    }
    fn path(&self, id: &str) -> Result<Option<PathBuf>> {
        let mut index = self.index.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(path) = index.paths.get(id)
            && path.try_exists()?
        {
            return Ok(Some(path.clone()));
        }
        if index.scanned.is_none_or(|t| t.elapsed().as_secs() >= 5) {
            index.paths = rollouts(&self.home)?;
            index.scanned = Some(std::time::Instant::now());
        }
        Ok(index.paths.get(id).filter(|p| p.is_file()).cloned())
    }

    #[cfg(target_os = "linux")]
    pub fn check_parked(&self, id: &str) -> Result<()> {
        use std::os::unix::fs::MetadataExt;
        if !valid_id(id) {
            bail!("Invalid Codex thread ID")
        }
        let path = self
            .path(id)?
            .context("Codex rollout missing or inaccessible")?;
        let meta = metadata(&path, id).context("Cannot verify Codex rollout")?;
        if !meta.interactive() {
            bail!("Not an interactive Codex thread")
        }
        let lock = self
            .home
            .join("thread-writer-locks")
            .join(format!("{id}.lock"));
        if lock.try_exists()? {
            let inode = lock.metadata()?.ino();
            if fs::read_to_string("/proc/locks")?
                .lines()
                .filter_map(linux::writer)
                .any(|(_, i)| i == inode)
            {
                bail!("Codex thread has a writer, refusing duplicate resume")
            }
        }
        Ok(())
    }
    pub fn summary(&self, id: &str) -> Option<crate::transcript::Transcript> {
        let path = self.path(id).ok()??;
        if !metadata(&path, id).ok()?.interactive() {
            return None;
        }
        Some(self.read(&path, id))
    }
    pub(crate) fn read(&self, path: &Path, id: &str) -> crate::transcript::Transcript {
        let mut summary = self.cache.cached(path, answer::read);
        summary.title = self.thread_name(id);
        summary
    }

    pub fn thread_name(&self, id: &str) -> Option<String> {
        #[derive(Deserialize)]
        struct Entry {
            id: String,
            thread_name: String,
        }

        let path = self.home.join("session_index.jsonl");
        let meta = path.metadata().ok()?;
        let stamp = (meta.len(), meta.modified().ok()?);
        let mut index = self.index.lock().unwrap_or_else(|e| e.into_inner());
        if index.names_stamp != Some(stamp) {
            let bytes = fs::read(path).ok()?;
            index.names.clear();
            for line in bytes.split(|&b| b == b'\n') {
                if let Ok(entry) = serde_json::from_slice::<Entry>(line) {
                    let name = entry.thread_name.trim();
                    if !name.is_empty() && !name.contains(char::is_control) {
                        index.names.insert(entry.id, name.to_owned());
                    }
                }
            }
            index.names_stamp = Some(stamp);
        }
        index.names.get(id).cloned()
    }
    #[cfg(not(target_os = "linux"))]
    pub fn discover(&self) -> Result<Vec<Thread>> {
        bail!("Codex discovery requires Linux")
    }
    #[cfg(target_os = "linux")]
    pub fn discover(&self) -> Result<Vec<Thread>> {
        linux::scan(self, Path::new("/proc")).context("Codex discovery unavailable")
    }
}

mod answer;

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::collections::HashMap;
    use std::os::unix::fs::MetadataExt;

    pub(super) fn writer(line: &str) -> Option<(u32, u64)> {
        let mut words = line.split_whitespace();
        words.next()?;
        if words.next()? != "FLOCK" || words.next()? != "ADVISORY" || words.next()? != "WRITE" {
            return None;
        }
        let pid = words.next()?.parse().ok()?;
        let ino = words.next()?.rsplit(':').next()?.parse().ok()?;
        Some((pid, ino))
    }

    fn interactive(cmd: &[u8]) -> bool {
        if cmd.is_empty() {
            return false;
        }
        let mut args = cmd.split(|b| *b == 0).skip(1);
        while let Some(arg) = args.next() {
            match arg {
                b"-c"
                | b"--config"
                | b"-C"
                | b"--cd"
                | b"-m"
                | b"--model"
                | b"--profile"
                | b"-p"
                | b"--sandbox"
                | b"-s"
                | b"--enable"
                | b"--disable"
                | b"--add-dir"
                | b"--image"
                | b"-i"
                | b"--ask-for-approval"
                | b"-a" => {
                    args.next();
                }
                b"resume" | b"fork" => return true,
                b"exec" | b"e" | b"app-server" | b"mcp-server" | b"review" | b"server" => {
                    return false;
                }
                _ if arg.starts_with(b"-") || arg.is_empty() => (),
                _ => continue,
            }
        }
        true
    }

    fn owner(dir: &Path, pid: u32, file: &fs::Metadata) -> Result<Option<u64>> {
        let start = || crate::live::terminal_start(dir);
        let Some(ticks) = start()? else {
            return Ok(None);
        };
        if fs::read_link(dir.join("exe"))?.file_name() != Some("codex".as_ref())
            || !interactive(&fs::read(dir.join("cmdline"))?)
        {
            return Ok(None);
        }
        for entry in fs::read_dir(dir.join("fd"))? {
            let entry = entry?;
            let fd = match fs::metadata(entry.path()) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                result => result?,
            };
            if (fd.dev(), fd.ino()) != (file.dev(), file.ino()) {
                continue;
            }
            let info = fs::read_to_string(dir.join("fdinfo").join(entry.file_name()))?;
            if info
                .lines()
                .filter_map(|s| s.strip_prefix("lock:"))
                .any(|s| writer(s) == Some((pid, file.ino())))
                && start()? == Some(ticks)
            {
                return Ok(Some(ticks));
            }
        }
        Ok(None)
    }

    pub(super) fn scan(reader: &Reader, proc: &Path) -> Result<Vec<Thread>> {
        let mut files = HashMap::new();
        for entry in fs::read_dir(reader.home.join("thread-writer-locks"))? {
            let entry = entry?;
            let name = entry.file_name();
            if let Some(id) = name.to_str().and_then(|s| s.strip_suffix(".lock"))
                && valid_id(id)
                && entry.file_type()?.is_file()
            {
                let file = entry.metadata()?;
                if files.insert(file.ino(), (id.to_owned(), file)).is_some() {
                    bail!("ambiguous Codex lock inode")
                }
            }
        }
        let locks = fs::read_to_string(proc.join("locks"))?;
        let mut owned = vec![];
        for (pid, ino) in locks.lines().filter_map(writer) {
            if let Some((id, file)) = files.get(&ino)
                && let Some(ticks) = owner(&proc.join(pid.to_string()), pid, file)?
            {
                owned.push((pid, ticks, id));
            }
        }
        if owned.is_empty() {
            return Ok(vec![]);
        }

        let mut threads = vec![];
        for &(pid, start_ticks, id) in &owned {
            let Some(path) = reader.path(id)? else {
                continue;
            };
            let meta = metadata(&path, id)?;
            if !meta.interactive() {
                continue;
            }
            let exclusive = owned
                .iter()
                .filter(|(p, _, i)| *p == pid || i == &id)
                .count()
                == 1;
            threads.push(Thread {
                pid,
                start_ticks,
                exclusive,
                path,
                meta,
            });
        }
        Ok(threads)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::os::unix::fs::symlink;
        #[test]
        fn locks_require_current_owner_and_interactive_metadata() -> Result<()> {
            let root = std::env::temp_dir().join(format!(
                "claustro-locks-{}",
                Timestamp::now().as_nanosecond()
            ));
            let dir = root.join("42");
            let locks = root.join("thread-writer-locks");
            let day = root.join("sessions/2026/01/01");
            for path in [&locks, &day, &dir.join("fd"), &dir.join("fdinfo")] {
                fs::create_dir_all(path)?
            }
            let scan = || super::scan(&Reader::new(root.clone()), &root);
            assert!(scan().is_err());
            fs::write(root.join("locks"), "")?;
            symlink("/bin/codex", dir.join("exe"))?;
            fs::write(
                dir.join("stat"),
                format!("42 (codex) S 1 1 1 34850 {}123", "0 ".repeat(14)),
            )?;
            fs::write(dir.join("cmdline"), b"codex\0resume\0")?;
            let mut table = String::new();
            for n in 1..=3 {
                let id = format!("00000000-0000-0000-0000-{n:012}");
                let lock = locks.join(format!("{id}.lock"));
                fs::write(&lock, "")?;
                let line = format!(
                    "{n}: FLOCK ADVISORY WRITE 42 00:01:{} 0 EOF\n",
                    lock.metadata()?.ino()
                );
                let source = if n == 3 { "subagent" } else { "user" };
                fs::write(day.join(format!("rollout-x-{id}.jsonl")),serde_json::json!({"type":"session_meta","payload":{"id":id,"cwd":"/same","timestamp":"2026-01-01T00:00:00Z","source":"cli","originator":"codex-tui","thread_source":source}}).to_string())?;
                if n == 1 {
                    assert!(scan()?.is_empty())
                }
                table.push_str(&line);
                fs::write(root.join("locks"), &table)?;
                if n == 1 {
                    assert!(scan()?.is_empty())
                }
                symlink(lock, dir.join(format!("fd/{n}")))?;
                fs::write(dir.join(format!("fdinfo/{n}")), format!("lock: {line}"))?;
                let rows = scan()?;
                assert_eq!(rows.len(), n.min(2));
                assert_eq!(rows[0].exclusive, n == 1);
            }
            fs::remove_file(dir.join("fd/1"))?;
            assert!(scan()?[0].meta.id.ends_with('2'));
            for arg in ["exec", "app-server", "mcp-server"] {
                fs::write(dir.join("cmdline"), format!("codex\0{arg}\0resume"))?;
                assert!(scan()?.is_empty());
            }
            fs::remove_dir_all(root)?;
            Ok(())
        }
    }
}

#[test]
fn thread_names_refresh_independently_of_rollouts() -> Result<()> {
    let home = std::env::temp_dir().join(format!(
        "claustro-names-{}",
        Timestamp::now().as_nanosecond()
    ));
    fs::create_dir(&home)?;
    let reader = Reader::new(home.clone());
    let rollout = home.join("rollout.jsonl");
    let index = home.join("session_index.jsonl");
    fs::write(&rollout, "")?;
    assert_eq!(reader.read(&rollout, "a").title, None);
    let first = r#"{"id":"a","thread_name":"First"}"#;
    fs::write(&index, first)?;
    assert_eq!(reader.read(&rollout, "a").title.as_deref(), Some("First"));
    fs::write(
        &index,
        format!(
            r#"{first}
{{"id":"a","thread_name":"Renamed"}}
{{"id":"b","thread_name":"Other"}}
{{"id":"a","thread_name":" "}}
{{"id":"a","#
        ),
    )?;
    assert_eq!(reader.read(&rollout, "a").title.as_deref(), Some("Renamed"));
    assert_eq!(reader.read(&rollout, "c").title, None);
    fs::remove_dir_all(home)?;
    Ok(())
}
