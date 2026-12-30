//! Claude Code, Codex and Grok sessions running now, joined with the pane or window they run in and
//! their transcript.
//!
//! `claude agents --json` is the authority on which Claude sessions are alive; the per-process
//! session files, tmux and the transcripts only enrich its entries.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, bail};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::host::{self, Backend, Host, HostKind, Process};
use crate::transcript::{self, Transcript};

pub use crate::host::Pane;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    #[default]
    Claude,
    Codex,
    Grok,
}
impl Provider {
    pub fn label(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Grok => "grok",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Key {
    #[serde(default)]
    pub provider: Provider,
    pub session_id: String,
}
impl Key {
    pub fn claude(id: impl Into<String>) -> Self {
        Self {
            provider: Provider::Claude,
            session_id: id.into(),
        }
    }
}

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

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSession {
    #[serde(skip)]
    pub writer: Option<Writer>,
    pub pid: u32,
    #[serde(flatten)]
    pub key: Key,
    pub name: String,
    pub cwd: PathBuf,
    pub kind: Kind,
    pub status: Status,
    pub started_at: Timestamp,
    /// Latest of the start, the session file's updates and the transcript's mtime.
    pub active_at: Timestamp,
    pub version: Option<String>,
    /// The nearest program hosting the process: `tmux`, `zellij`, `alacritty`, `code`, `ssh`…
    pub host: Option<String>,
    pub pane: Option<Pane>,
    pub transcript: Option<Transcript>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Writer {
    pub start_ticks: u64,
    pub exclusive: bool,
}

impl LiveSession {
    pub fn title(&self) -> Option<&str> {
        self.transcript.as_ref()?.title.as_deref()
    }

    /// The pane's target, else the host, else `-`.
    pub fn place(&self) -> &str {
        self.pane
            .as_ref()
            .map(|p| p.target.as_str())
            .or(self.host.as_deref())
            .unwrap_or("-")
    }
}

/// Where the live data comes from; tests pass fixtures.
pub trait Source {
    /// Final lock check after any slow host queries.
    fn verify_writer(&self, _key: &Key, _pid: u32, _ticks: u64) -> anyhow::Result<()> {
        Ok(())
    }
    fn check_resume(&self, key: &Key) -> anyhow::Result<()> {
        self.summary(key)
            .context("Transcript missing or inaccessible")?;
        Ok(())
    }
    fn grok(&self) -> anyhow::Result<Vec<LiveSession>> {
        Ok(vec![])
    }
    fn codex(&self) -> anyhow::Result<Vec<LiveSession>> {
        Ok(vec![])
    }

    fn summary(&self, key: &Key) -> Option<Transcript> {
        match key.provider {
            Provider::Claude => self.transcript(&key.session_id),
            Provider::Codex | Provider::Grok => None,
        }
    }
    fn agents(&self) -> anyhow::Result<Vec<Agent>>;
    fn session_file(&self, pid: u32) -> Option<SessionFile>;
    /// Every visible process.
    fn processes(&self) -> HashMap<u32, Process>;
    /// The `ZELLIJ_`, `HERDR_` and `KITTY_` variables of `pid`; empty when unreadable.
    fn environ(&self, pid: u32) -> HashMap<String, String>;
    /// Stdout of a read-only query such as `tmux list-panes`; `None` when it fails.
    fn query(&self, program: &str, args: &[&str]) -> Option<String>;
    fn transcript(&self, session_id: &str) -> Option<Transcript>;
}

/// This machine: the `claude` command, the hosts' commands, `~/.claude` and the process
/// table.
#[derive(Debug, Clone)]
pub struct Machine {
    grok: crate::grok::Reader,
    pub codex: std::sync::Arc<crate::codex::Reader>,
    pub claude_home: PathBuf,
    pub transcripts: std::sync::Arc<transcript::Cache>,
}

impl Default for Machine {
    fn default() -> Self {
        Self {
            grok: Default::default(),
            claude_home: claude_home(),
            codex: std::sync::Arc::new(crate::codex::Reader::new(crate::codex::home())),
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
    fn verify_writer(&self, key: &Key, pid: u32, ticks: u64) -> anyhow::Result<()> {
        if key.provider == Provider::Grok {
            return self.grok.verify(&key.session_id, pid, ticks);
        }
        let id = &key.session_id;
        if !self
            .codex
            .discover()?
            .iter()
            .any(|t| t.pid == pid && t.start_ticks == ticks && t.meta.id == *id && t.exclusive)
        {
            bail!("Codex writer changed during verification")
        }
        Ok(())
    }
    fn check_resume(&self, key: &Key) -> anyhow::Result<()> {
        match key.provider {
            Provider::Grok => self.grok.check_parked(&key.session_id),
            Provider::Claude => {
                self.summary(key)
                    .context("Claude transcript missing or inaccessible")?;
                Ok(())
            }
            #[cfg(target_os = "linux")]
            Provider::Codex => self.codex.check_parked(&key.session_id),
            #[cfg(not(target_os = "linux"))]
            Provider::Codex => bail!("Codex discovery requires Linux"),
        }
    }
    fn grok(&self) -> anyhow::Result<Vec<LiveSession>> {
        self.grok.discover()
    }
    fn codex(&self) -> anyhow::Result<Vec<LiveSession>> {
        Ok(self
            .codex
            .discover()?
            .into_iter()
            .map(|t| {
                let summary = self.codex.read(&t.path, &t.meta.id);
                LiveSession {
                    pid: t.pid,
                    writer: Some(Writer {
                        start_ticks: t.start_ticks,
                        exclusive: t.exclusive,
                    }),
                    name: summary
                        .title
                        .clone()
                        .unwrap_or_else(|| format!("thread-{}", &t.meta.id[..8])),
                    key: Key {
                        provider: Provider::Codex,
                        session_id: t.meta.id,
                    },
                    cwd: t.meta.cwd,
                    kind: Kind::Interactive,
                    status: summary.turn.unwrap_or(Status::Unknown),
                    started_at: t.meta.timestamp,
                    active_at: summary.modified_at.unwrap_or(t.meta.timestamp),
                    version: t.meta.cli_version,
                    host: None,
                    pane: None,
                    transcript: Some(summary),
                }
            })
            .collect())
    }
    fn summary(&self, key: &Key) -> Option<Transcript> {
        match key.provider {
            Provider::Claude => self.transcript(&key.session_id),
            Provider::Grok => self.grok.summary(&key.session_id),
            Provider::Codex => self.codex.summary(&key.session_id),
        }
    }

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

    fn processes(&self) -> HashMap<u32, Process> {
        let Some(system) = processes(None, false) else {
            return HashMap::new();
        };
        system
            .processes()
            .iter()
            .map(|(pid, process)| {
                let entry = Process {
                    parent: process.parent().map(|p| p.as_u32()),
                    name: process.name().to_string_lossy().into_owned(),
                };
                (pid.as_u32(), entry)
            })
            .collect()
    }

    fn environ(&self, pid: u32) -> HashMap<String, String> {
        let system = processes(Some(pid), true);
        let Some(process) = system
            .as_ref()
            .and_then(|s| s.process(sysinfo::Pid::from_u32(pid)))
        else {
            return HashMap::new();
        };
        process
            .environ()
            .iter()
            .filter_map(|pair| {
                let (key, value) = pair.to_str()?.split_once('=')?;
                ["ZELLIJ_", "HERDR_", "KITTY_"]
                    .iter()
                    .any(|prefix| key.starts_with(prefix))
                    .then(|| (key.to_owned(), value.to_owned()))
            })
            .collect()
    }

    fn query(&self, program: &str, args: &[&str]) -> Option<String> {
        Command::new(program)
            .args(args)
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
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

/// The process table, of `pid` alone or of every process: parents, names and states, and
/// environments when asked. `None` when the platform's process table cannot be read.
pub fn processes(pid: Option<u32>, environ: bool) -> Option<sysinfo::System> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
    let mut system = sysinfo::System::new().ok()?;
    let only = pid.map(|pid| [Pid::from_u32(pid)]);
    let which = match &only {
        Some(pid) => ProcessesToUpdate::Some(pid),
        None => ProcessesToUpdate::All,
    };
    let mut kind = ProcessRefreshKind::nothing().without_tasks();
    if environ {
        kind = kind.with_environ(UpdateKind::Always);
    }
    system.refresh_processes_specifics(which, true, kind);
    Some(system)
}

#[derive(Debug, Clone, Default)]
pub struct Scan {
    pub sessions: Vec<LiveSession>,
    pub failures: Vec<(Provider, String)>,
}
impl Scan {
    pub fn warning(&self) -> Option<String> {
        (!self.failures.is_empty()).then(|| {
            self.failures
                .iter()
                .map(|(p, e)| format!("{}: {e}", p.label()))
                .collect::<Vec<_>>()
                .join(" | ")
        })
    }
}

pub fn scan(source: &impl Source) -> Scan {
    let mut scan = Scan::default();
    for provider in [Provider::Claude, Provider::Codex, Provider::Grok] {
        match load_provider(source, provider) {
            Ok(rows) => scan.sessions.extend(rows),
            Err(e) => scan.failures.push((provider, format!("{e:#}"))),
        }
    }
    scan.sessions
        .sort_by_key(|s| std::cmp::Reverse(s.active_at));
    scan
}

pub fn load_provider(source: &impl Source, provider: Provider) -> anyhow::Result<Vec<LiveSession>> {
    let mut rows = match provider {
        Provider::Claude => return load(source),
        Provider::Codex => source.codex()?,
        Provider::Grok => source.grok()?,
    };
    if rows.is_empty() {
        return Ok(rows);
    }
    let processes = source.processes();
    let mut queries = Queries {
        source,
        cache: HashMap::new(),
    };
    for row in &mut rows {
        if let Some(h) = host::find(row.pid, &processes) {
            row.host = Some(h.label());
            row.pane = locate(&h, row.pid, &row.key, None, &processes, &mut queries);
        }
    }
    Ok(rows)
}

/// Claude only, including fresh verification for Claude actions.
pub fn load(source: &impl Source) -> anyhow::Result<Vec<LiveSession>> {
    let agents = source.agents()?;
    let processes = source.processes();
    let mut queries = Queries {
        source,
        cache: HashMap::new(),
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
            let key = Key::claude(agent.session_id);
            let host = host::find(agent.pid, &processes);
            let pane = host
                .as_ref()
                .and_then(|h| locate(h, agent.pid, &key, file.as_ref(), &processes, &mut queries));
            let transcript = source.transcript(&key.session_id);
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
                key,
                writer: None,
                name: agent.name,
                cwd: agent.cwd,
                kind: agent.kind,
                status: agent.status,
                started_at,
                active_at,
                version: file.and_then(|f| f.version),
                host: host.map(|h| h.label()),
                pane,
                transcript,
            }
        })
        .collect();
    sessions.sort_by_key(|s| std::cmp::Reverse(s.active_at));
    Ok(sessions)
}

/// Each query runs once per load.
struct Queries<'a, S> {
    source: &'a S,
    cache: HashMap<Vec<String>, Option<String>>,
}

impl<S: Source> Queries<'_, S> {
    fn get(&mut self, program: &str, args: &[&str]) -> Option<String> {
        let key: Vec<String> = std::iter::once(program)
            .chain(args.iter().copied())
            .map(str::to_owned)
            .collect();
        self.cache
            .entry(key)
            .or_insert_with(|| self.source.query(program, args))
            .clone()
    }
}

/// The pane or window `agent` runs in, under `host`.
fn locate<S: Source>(
    host: &Host,
    pid: u32,
    key: &Key,
    file: Option<&SessionFile>,
    processes: &HashMap<u32, Process>,
    queries: &mut Queries<S>,
) -> Option<Pane> {
    let sole = host::sole(pid, host.root, processes);
    match host.kind {
        HostKind::Tmux => {
            let listing = queries.get("tmux", &["list-panes", "-a", "-F", PANE_FORMAT])?;
            resolve_pane(pid, file, &parse_panes(&listing), processes)
        }
        HostKind::Zellij => {
            let env = queries.source.environ(pid);
            let session = env.get("ZELLIJ_SESSION_NAME")?;
            let id: u32 = env.get("ZELLIJ_PANE_ID")?.parse().ok()?;
            let listing = queries.get(
                "zellij",
                &["-s", session, "action", "list-panes", "-t", "-j"],
            )?;
            let pane = host::parse_zellij_panes(&listing)
                .into_iter()
                .find(|p| p.id == id)?;
            Some(Pane {
                backend: Backend::Zellij,
                target: format!("{session}:{}.{id}", pane.tab_position.unwrap_or(0) + 1),
                session: session.clone(),
                title: pane.tab_name.unwrap_or_default(),
                tab: pane.tab_id.map(|t| t.to_string()).unwrap_or_default(),
                id: format!("terminal_{id}"),
                shell_pid: host.root,
                sole,
            })
        }
        HostKind::Herdr => herdr(host, pid, key, sole, queries),
        HostKind::Kitty => kitty(host, pid, sole, queries).or_else(|| window(host, sole, queries)),
        HostKind::Terminal => window(host, sole, queries),
        HostKind::Editor | HostKind::Ssh => None,
    }
}

fn herdr<S: Source>(
    host: &Host,
    pid: u32,
    key: &Key,
    sole: bool,
    queries: &mut Queries<S>,
) -> Option<Pane> {
    let env = queries.source.environ(pid);
    let session = host::herdr_session(env.get("HERDR_SESSION").cloned().unwrap_or_default());
    // herdr's Claude integration reports the session id, which survives pane moves; the
    // pane id inherited through the environment does not.
    let by_session = queries
        .get("herdr", &host::herdr_args(&session, &["agent", "list"]))
        .and_then(|json| {
            host::parse_herdr_panes(&json).into_iter().find(|p| {
                p.agent_session
                    .as_ref()
                    .is_some_and(|s| key.provider == Provider::Claude && s.value == key.session_id)
            })
        });
    let pane = match by_session {
        Some(pane) => pane,
        None => {
            let id = env.get("HERDR_PANE_ID")?;
            let json = queries.get("herdr", &host::herdr_args(&session, &["pane", "list"]))?;
            host::parse_herdr_panes(&json)
                .into_iter()
                .find(|p| &p.pane_id == id)?
        }
    };
    let workspaces = queries
        .get("herdr", &host::herdr_args(&session, &["workspace", "list"]))
        .map(|json| host::parse_herdr_workspaces(&json))
        .unwrap_or_default();
    Some(Pane {
        backend: Backend::Herdr,
        target: if session.is_empty() {
            pane.pane_id.clone()
        } else {
            format!("{session}/{}", pane.pane_id)
        },
        title: workspaces
            .get(&pane.workspace_id)
            .cloned()
            .unwrap_or_default(),
        session,
        tab: pane.tab_id,
        id: pane.pane_id,
        shell_pid: host.root,
        sole,
    })
}

/// The kitty window, through kitty's remote control socket.
fn kitty<S: Source>(host: &Host, pid: u32, sole: bool, queries: &mut Queries<S>) -> Option<Pane> {
    let env = queries.source.environ(pid);
    let socket = env.get("KITTY_LISTEN_ON")?;
    let id: u32 = env.get("KITTY_WINDOW_ID")?.parse().ok()?;
    let listing = queries.get("kitty", &["@", "--to", socket, "ls"])?;
    let window = host::parse_kitty_windows(&listing)
        .into_iter()
        .find(|w| w.id == id && w.pid == host.root)?;
    Some(Pane {
        backend: Backend::Kitty,
        target: format!("kitty:{id}"),
        session: socket.clone(),
        title: window.tab_title,
        tab: String::new(),
        id: id.to_string(),
        shell_pid: host.root,
        sole,
    })
}

/// The host's only window, through Hyprland. A terminal serving several windows from
/// one process gives none: its pid cannot tell them apart.
fn window<S: Source>(host: &Host, sole: bool, queries: &mut Queries<S>) -> Option<Pane> {
    let windows: Vec<_> = host::parse_windows(&queries.get("hyprctl", &["clients", "-j"])?)
        .into_iter()
        .filter(|w| w.pid == i64::from(host.pid))
        .collect();
    let [window] = windows.as_slice() else {
        return None;
    };
    Some(Pane {
        backend: Backend::Window,
        target: host.label(),
        session: String::new(),
        title: window.title.clone(),
        tab: String::new(),
        id: window.address.clone(),
        shell_pid: host.root,
        sole,
    })
}

/// The tmux pane whose shell is `pid` or one of its ancestors. The session file's `tmux`
/// field is tried first, and only trusted when that ancestry holds.
pub fn resolve_pane(
    pid: u32,
    file: Option<&SessionFile>,
    panes: &[TmuxPane],
    processes: &HashMap<u32, Process>,
) -> Option<Pane> {
    let chain = host::ancestry(pid, processes);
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
    Some(Pane {
        backend: Backend::Tmux,
        target: format!(
            "{}:{}.{}",
            found.session_name, found.window_index, found.pane_index
        ),
        session: found.session_name.clone(),
        title: found.window_name.clone(),
        tab: found.window_id.clone(),
        id: found.pane_id.clone(),
        shell_pid: found.pane_pid,
        sole: host::sole(pid, found.pane_pid, processes),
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

/// Resolve the shell again after the writer exits. A new job in that shell
/// or a pane reassigned to a different shell must survive.
/// Only a busy but otherwise verified shell is worth retrying.
pub(crate) fn empty_pane(source: &impl Source, key: &Key, shown: &Pane) -> Option<bool> {
    let processes = source.processes();
    let shell = shown.shell_pid;
    let host = host::find(shell, &processes)?;
    let mut queries = Queries {
        source,
        cache: HashMap::new(),
    };
    let current = locate(&host, shell, key, None, &processes, &mut queries)?;
    if !current.same(shown) || current.shell_pid != shell || !current.closable() {
        return None;
    }
    Some(!processes.values().any(|p| p.parent == Some(shell)))
}

#[cfg(target_os = "linux")]
pub(crate) fn terminal_start(dir: &Path) -> anyhow::Result<Option<u64>> {
    let stat = std::fs::read_to_string(dir.join("stat"))?;
    let mut fields = stat
        .rsplit_once(')')
        .context("malformed process stat")?
        .1
        .split_whitespace();
    if fields.nth(4).context("missing controlling terminal")? == "0" {
        return Ok(None);
    }
    Ok(Some(
        fields.nth(14).context("missing process start")?.parse()?,
    ))
}
