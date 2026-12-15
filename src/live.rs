//! Claude Code sessions running now, joined with their tmux pane and transcript.
//!
//! `claude agents --json` is the authority on which sessions are alive; the per-process
//! session files, tmux and the transcripts only enrich its entries.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, bail};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::transcript::{self, Transcript};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Busy,
    Idle,
    #[serde(other)]
    Unknown,
}

impl Status {
    /// The word shown to the user; the same as the JSON value.
    pub fn label(self) -> &'static str {
        match self {
            Status::Busy => "busy",
            Status::Idle => "idle",
            Status::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Interactive,
    Background,
    #[serde(other)]
    Unknown,
}

/// One entry of `claude agents --json`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Agent {
    pub pid: u32,
    pub cwd: PathBuf,
    pub kind: Kind,
    /// Milliseconds since the epoch.
    pub started_at: i64,
    pub session_id: String,
    #[serde(default)]
    pub name: String,
    pub status: Status,
}

/// The fields read from `~/.claude/sessions/<pid>.json`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionFile {
    pub session_id: Option<String>,
    /// `<session_name>:<window_id>.<pane_id>`.
    pub tmux: Option<String>,
    pub version: Option<String>,
    pub name_source: Option<String>,
    pub updated_at: Option<i64>,
    pub status_updated_at: Option<i64>,
}

/// One line of `tmux list-panes -a -F PANE_FORMAT`.
#[derive(Debug, Clone, PartialEq)]
pub struct TmuxPane {
    pub session_name: String,
    pub window_id: String,
    pub window_index: u32,
    pub window_name: String,
    pub pane_index: u32,
    pub pane_id: String,
    pub pane_pid: u32,
    pub current_command: String,
}

pub const PANE_FORMAT: &str = "#{session_name}\t#{window_id}\t#{window_index}\t#{window_name}\t#{pane_index}\t#{pane_id}\t#{pane_pid}\t#{pane_current_command}";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pane {
    /// `<session_name>:<window_index>.<pane_index>`, usable with `tmux -t`.
    pub target: String,
    pub session_name: String,
    pub window_index: u32,
    pub window_name: String,
    /// Stable id (`%42`); the one used to act on the pane.
    pub pane_id: String,
    pub shell_pid: u32,
    /// The pane runs nothing but this Claude process, so killing the pane loses nothing else.
    pub sole: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSession {
    pub pid: u32,
    pub session_id: String,
    pub name: String,
    pub cwd: PathBuf,
    pub kind: Kind,
    pub status: Status,
    pub started_at: Timestamp,
    /// Latest of the start, the session file's updates and the transcript's mtime.
    pub active_at: Timestamp,
    pub version: Option<String>,
    pub pane: Option<Pane>,
    pub transcript: Option<Transcript>,
}

impl LiveSession {
    pub fn title(&self) -> Option<&str> {
        self.transcript.as_ref()?.title.as_deref()
    }
}

/// Where the live data comes from; tests pass fixtures.
pub trait Source {
    fn agents(&self) -> anyhow::Result<Vec<Agent>>;
    fn session_file(&self, pid: u32) -> Option<SessionFile>;
    /// Empty when there is no tmux server.
    fn panes(&self) -> Vec<TmuxPane>;
    /// pid to parent pid, for every visible process.
    fn parents(&self) -> HashMap<u32, u32>;
    fn transcript(&self, session_id: &str) -> Option<Transcript>;
}

/// This machine: the `claude` and `tmux` commands, `~/.claude` and the process table.
#[derive(Debug, Clone)]
pub struct Machine {
    pub claude_home: PathBuf,
    pub transcripts: std::sync::Arc<transcript::Cache>,
}

impl Default for Machine {
    fn default() -> Self {
        Self {
            claude_home: claude_home(),
            transcripts: Default::default(),
        }
    }
}

pub fn claude_home() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::home_dir().unwrap_or_default().join(".claude"))
}

impl Source for Machine {
    fn agents(&self) -> anyhow::Result<Vec<Agent>> {
        let run = |program: &str| Command::new(program).args(["agents", "--json"]).output();
        let mut output = run("claude");
        // An npm install on Windows provides `claude.cmd`, which `Command` does not find.
        if cfg!(windows)
            && output
                .as_ref()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            output = run("claude.cmd");
        }
        let output = output.context("running `claude agents --json`")?;
        if !output.status.success() {
            bail!(
                "`claude agents --json` failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        parse_agents(&String::from_utf8_lossy(&output.stdout))
    }

    fn session_file(&self, pid: u32) -> Option<SessionFile> {
        read_session_file(&self.claude_home.join("sessions"), pid)
    }

    fn panes(&self) -> Vec<TmuxPane> {
        Command::new("tmux")
            .args(["list-panes", "-a", "-F", PANE_FORMAT])
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| parse_panes(&String::from_utf8_lossy(&output.stdout)))
            .unwrap_or_default()
    }

    fn parents(&self) -> HashMap<u32, u32> {
        let Some(system) = processes(None) else {
            return HashMap::new();
        };
        system
            .processes()
            .iter()
            .filter_map(|(pid, process)| Some((pid.as_u32(), process.parent()?.as_u32())))
            .collect()
    }

    fn transcript(&self, session_id: &str) -> Option<Transcript> {
        transcript::find(&self.claude_home.join("projects"), session_id)
            .map(|path| self.transcripts.read(&path))
    }
}

pub fn parse_agents(json: &str) -> anyhow::Result<Vec<Agent>> {
    serde_json::from_str(json).context("parsing `claude agents --json`")
}

pub fn read_session_file(dir: &Path, pid: u32) -> Option<SessionFile> {
    let text = std::fs::read_to_string(dir.join(format!("{pid}.json"))).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn parse_panes(text: &str) -> Vec<TmuxPane> {
    text.lines()
        .filter_map(|line| {
            let mut f = line.split('\t');
            Some(TmuxPane {
                session_name: f.next()?.to_owned(),
                window_id: f.next()?.to_owned(),
                window_index: f.next()?.parse().ok()?,
                window_name: f.next()?.to_owned(),
                pane_index: f.next()?.parse().ok()?,
                pane_id: f.next()?.to_owned(),
                pane_pid: f.next()?.parse().ok()?,
                current_command: f.next().unwrap_or_default().to_owned(),
            })
        })
        .collect()
}

/// The process table, of `pid` alone or of every process; parents and states only.
/// `None` when the platform's process table cannot be read.
pub fn processes(pid: Option<u32>) -> Option<sysinfo::System> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate};
    let mut system = sysinfo::System::new().ok()?;
    let only = pid.map(|pid| [Pid::from_u32(pid)]);
    let which = match &only {
        Some(pid) => ProcessesToUpdate::Some(pid),
        None => ProcessesToUpdate::All,
    };
    system.refresh_processes_specifics(which, true, ProcessRefreshKind::nothing().without_tasks());
    Some(system)
}

/// Loads and joins every source. Only a failing `claude agents` is an error.
pub fn load(source: &impl Source) -> anyhow::Result<Vec<LiveSession>> {
    let agents = source.agents()?;
    let panes = source.panes();
    let parents = if panes.is_empty() {
        HashMap::new()
    } else {
        source.parents()
    };
    let mut sessions: Vec<LiveSession> = agents
        .into_iter()
        .map(|agent| {
            // A file left by an earlier process under the same pid is ignored.
            let file = source.session_file(agent.pid).filter(|file| {
                file.session_id
                    .as_deref()
                    .is_none_or(|id| id == agent.session_id)
            });
            let pane = resolve_pane(agent.pid, file.as_ref(), &panes, &parents);
            let transcript = source.transcript(&agent.session_id);
            let started_at = Timestamp::from_millisecond(agent.started_at).unwrap_or_default();
            let active_at = [
                Some(started_at),
                file.as_ref()
                    .and_then(|f| f.updated_at.max(f.status_updated_at))
                    .and_then(|ms| Timestamp::from_millisecond(ms).ok()),
                transcript.as_ref().and_then(|t| t.modified_at),
            ]
            .into_iter()
            .flatten()
            .max()
            .unwrap_or_default();
            LiveSession {
                pid: agent.pid,
                session_id: agent.session_id,
                name: agent.name,
                cwd: agent.cwd,
                kind: agent.kind,
                status: agent.status,
                started_at,
                active_at,
                version: file.and_then(|f| f.version),
                pane,
                transcript,
            }
        })
        .collect();
    sessions.sort_by_key(|s| std::cmp::Reverse(s.active_at));
    Ok(sessions)
}

/// The pane whose shell is `pid` or one of its ancestors. The session file's `tmux`
/// field is tried first, and only trusted when that ancestry holds.
pub fn resolve_pane(
    pid: u32,
    file: Option<&SessionFile>,
    panes: &[TmuxPane],
    parents: &HashMap<u32, u32>,
) -> Option<Pane> {
    let mut chain = vec![pid];
    while let Some(&parent) = parents.get(chain.last()?) {
        if parent <= 1 || chain.contains(&parent) {
            break;
        }
        chain.push(parent);
    }
    let field_pane_id = file
        .and_then(|f| f.tmux.as_deref())
        .and_then(|tmux| tmux.rsplit_once('.'))
        .map(|(_, pane_id)| pane_id);
    let found = field_pane_id
        .and_then(|id| panes.iter().find(|p| p.pane_id == id))
        .filter(|p| chain.contains(&p.pane_pid))
        .or_else(|| {
            chain
                .iter()
                .find_map(|ancestor| panes.iter().find(|p| p.pane_pid == *ancestor))
        })?;
    let sole = found.pane_pid == pid
        || (parents.get(&pid) == Some(&found.pane_pid)
            && parents
                .iter()
                .filter(|&(_, parent)| *parent == found.pane_pid)
                .count()
                == 1);
    Some(Pane {
        target: format!(
            "{}:{}.{}",
            found.session_name, found.window_index, found.pane_index
        ),
        session_name: found.session_name.clone(),
        window_index: found.window_index,
        window_name: found.window_name.clone(),
        pane_id: found.pane_id.clone(),
        shell_pid: found.pane_pid,
        sole,
    })
}

/// `cwd` with the home directory shown as `~`.
pub fn tilde(path: &Path) -> String {
    match std::env::home_dir().and_then(|home| path.strip_prefix(home).ok().map(Path::to_owned)) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}
