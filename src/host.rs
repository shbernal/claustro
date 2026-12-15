//! Where a Claude process runs: the multiplexer, terminal or editor it runs under, found
//! by walking up its ancestors to the nearest program claustro knows, and the pane or
//! window in it.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// One entry of the process table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    pub parent: Option<u32>,
    pub name: String,
}

/// A kind of program that can host a Claude process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostKind {
    Tmux,
    Zellij,
    Herdr,
    Kitty,
    /// A terminal emulator claustro cannot drive, reached through the window manager.
    Terminal,
    /// An editor or IDE with a built-in terminal.
    Editor,
    Ssh,
}

const TERMINALS: &[&str] = &[
    "alacritty",
    "foot",
    "ghostty",
    "wezterm-gui",
    "gnome-terminal-server",
    "gnome-terminal-",
    "konsole",
    "xterm",
    "urxvt",
    "st",
    "xfce4-terminal",
    "tilix",
    "terminator",
    "rio",
    "warp",
    "terminal",
    "iterm2",
    "windowsterminal",
];

const EDITORS: &[&str] = &[
    "code",
    "code-oss",
    "codium",
    "cursor",
    "windsurf",
    "zed",
    "zed-editor",
    "nvim",
    "vim",
    "emacs",
    "idea",
    "pycharm",
    "webstorm",
    "goland",
    "rustrover",
    "clion",
];

/// The host kind a process name stands for. Names compare without case or `.exe`.
pub fn classify(name: &str) -> Option<HostKind> {
    let name = name.to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    Some(match name {
        // `tmux: server`; a `tmux: client` is never an ancestor of a pane.
        n if n.starts_with("tmux") => HostKind::Tmux,
        "zellij" => HostKind::Zellij,
        "herdr" => HostKind::Herdr,
        "kitty" => HostKind::Kitty,
        "sshd" | "sshd-session" => HostKind::Ssh,
        n if TERMINALS.contains(&n) => HostKind::Terminal,
        n if EDITORS.contains(&n) || n.starts_with("code helper") => HostKind::Editor,
        _ => return None,
    })
}

/// The nearest ancestor of a process that hosts it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    pub kind: HostKind,
    /// The host's process name, as the process table gives it.
    pub program: String,
    pub pid: u32,
    /// The host's child on the way down: the process the pane or window runs.
    pub root: u32,
}

impl Host {
    /// The word shown for the host.
    pub fn label(&self) -> String {
        match self.kind {
            HostKind::Tmux => "tmux".to_owned(),
            HostKind::Zellij => "zellij".to_owned(),
            HostKind::Herdr => "herdr".to_owned(),
            HostKind::Kitty => "kitty".to_owned(),
            HostKind::Ssh => "ssh".to_owned(),
            HostKind::Terminal | HostKind::Editor => {
                let name = self.program.to_ascii_lowercase();
                name.strip_suffix(".exe").unwrap_or(&name).to_owned()
            }
        }
    }
}

/// `pid` and its ancestors, nearest first.
pub fn ancestry(pid: u32, processes: &HashMap<u32, Process>) -> Vec<u32> {
    let mut chain = vec![pid];
    while let Some(parent) = processes.get(chain.last().unwrap()).and_then(|p| p.parent) {
        if parent <= 1 || chain.contains(&parent) {
            break;
        }
        chain.push(parent);
    }
    chain
}

/// The nearest ancestor of `pid` that is a known host.
pub fn find(pid: u32, processes: &HashMap<u32, Process>) -> Option<Host> {
    let chain = ancestry(pid, processes);
    chain.iter().enumerate().skip(1).find_map(|(i, &ancestor)| {
        let program = &processes.get(&ancestor)?.name;
        Some(Host {
            kind: classify(program)?,
            program: program.clone(),
            pid: ancestor,
            root: chain[i - 1],
        })
    })
}

/// The pane runs nothing but `pid`: it is the pane's own process, or the only child of it.
pub fn sole(pid: u32, root: u32, processes: &HashMap<u32, Process>) -> bool {
    root == pid
        || (processes.get(&pid).and_then(|p| p.parent) == Some(root)
            && processes
                .values()
                .filter(|p| p.parent == Some(root))
                .count()
                == 1)
}

/// What claustro can drive a pane or window through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    Tmux,
    Zellij,
    Herdr,
    Kitty,
    /// A terminal window, through the window manager (Hyprland).
    Window,
}

impl Backend {
    pub fn label(self) -> &'static str {
        match self {
            Backend::Tmux => "tmux",
            Backend::Zellij => "zellij",
            Backend::Herdr => "herdr",
            Backend::Kitty => "kitty",
            Backend::Window => "window",
        }
    }

    /// A multiplexer, whose panes a client attaches to.
    pub fn multiplexer(self) -> bool {
        matches!(self, Backend::Tmux | Backend::Zellij | Backend::Herdr)
    }
}

/// The pane or window a Claude process runs in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pane {
    pub backend: Backend,
    /// Shown to the user: `work:1.1` in tmux and zellij, `w1:p2` in herdr, `kitty:3`.
    pub target: String,
    /// The server the pane belongs to: the tmux, zellij or herdr session, or kitty's
    /// socket. Empty for a window, and for herdr's default session.
    pub session: String,
    /// The tmux window, zellij tab, herdr workspace or kitty tab name, or window title.
    pub title: String,
    /// The tmux window, zellij tab or herdr tab id; empty otherwise.
    pub tab: String,
    /// The stable id actions use: `%42`, `terminal_3`, `w1:p2`, kitty's window id, or the
    /// window address.
    pub id: String,
    pub shell_pid: u32,
    /// The pane runs nothing but this Claude process, so closing it loses nothing else.
    pub sole: bool,
}

impl Pane {
    /// `X` and `K` may close it. A window is never closed: that would close the terminal.
    pub fn closable(&self) -> bool {
        self.sole && self.backend != Backend::Window
    }

    pub fn same(&self, other: &Pane) -> bool {
        self.backend == other.backend && self.session == other.session && self.id == other.id
    }
}

/// Where claustro itself runs, which decides how it jumps and resumes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Here {
    pub backend: Option<Backend>,
    /// As in `Pane::session`.
    pub session: String,
    /// The herdr workspace, where a resumed session opens.
    pub workspace: String,
}

impl Here {
    pub fn is(&self, backend: Backend) -> bool {
        self.backend == Some(backend)
    }

    /// claustro's host, from its own ancestry and environment. Inside kitty without a
    /// remote control socket, nothing.
    pub fn find(processes: &HashMap<u32, Process>, env: impl Fn(&str) -> Option<String>) -> Here {
        let kind = find(std::process::id(), processes).map(|h| h.kind);
        let var = |key| env(key).unwrap_or_default();
        match kind {
            Some(HostKind::Tmux) if !var("TMUX").is_empty() => Here {
                backend: Some(Backend::Tmux),
                ..Here::default()
            },
            Some(HostKind::Zellij) => Here {
                backend: Some(Backend::Zellij),
                session: var("ZELLIJ_SESSION_NAME"),
                ..Here::default()
            },
            Some(HostKind::Herdr) => Here {
                backend: Some(Backend::Herdr),
                session: herdr_session(var("HERDR_SESSION")),
                workspace: var("HERDR_WORKSPACE_ID"),
            },
            Some(HostKind::Kitty) if !var("KITTY_LISTEN_ON").is_empty() => Here {
                backend: Some(Backend::Kitty),
                session: var("KITTY_LISTEN_ON"),
                ..Here::default()
            },
            _ => Here::default(),
        }
    }
}

/// The default herdr session is addressed without `--session`.
pub fn herdr_session(name: String) -> String {
    if name == "default" {
        String::new()
    } else {
        name
    }
}

/// `herdr [--session <s>] <args>`.
pub fn herdr_args<'a>(session: &'a str, args: &[&'a str]) -> Vec<&'a str> {
    let mut all = Vec::new();
    if !session.is_empty() {
        all.extend(["--session", session]);
    }
    all.extend(args);
    all
}

/// A terminal pane of `zellij action list-panes -t -j`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ZellijPane {
    pub id: u32,
    #[serde(default)]
    pub is_plugin: bool,
    #[serde(default)]
    pub tab_id: Option<u32>,
    #[serde(default)]
    pub tab_position: Option<u32>,
    #[serde(default)]
    pub tab_name: Option<String>,
}

pub fn parse_zellij_panes(json: &str) -> Vec<ZellijPane> {
    serde_json::from_str::<Vec<ZellijPane>>(json)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| !p.is_plugin)
        .collect()
}

/// A pane of `herdr pane list` or `herdr agent list`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct HerdrPane {
    pub pane_id: String,
    pub tab_id: String,
    pub workspace_id: String,
    /// The Claude session id herdr's integration reports for an agent pane.
    #[serde(default)]
    pub agent_session: Option<HerdrAgentSession>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct HerdrAgentSession {
    pub value: String,
}

/// The panes of `herdr pane list` or `herdr agent list`.
pub fn parse_herdr_panes(json: &str) -> Vec<HerdrPane> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let result = &value["result"];
    let list = result
        .get("agents")
        .or_else(|| result.get("panes"))
        .cloned()
        .unwrap_or_default();
    serde_json::from_value(list).unwrap_or_default()
}

/// Workspace id to label, from `herdr workspace list`.
pub fn parse_herdr_workspaces(json: &str) -> HashMap<String, String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return HashMap::new();
    };
    value["result"]["workspaces"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|w| {
            Some((
                w["workspace_id"].as_str()?.to_owned(),
                w["label"].as_str().unwrap_or_default().to_owned(),
            ))
        })
        .collect()
}

/// A window of `kitty @ ls`, with the title of its tab.
#[derive(Debug, Clone, PartialEq)]
pub struct KittyWindow {
    pub id: u32,
    pub pid: u32,
    pub tab_title: String,
}

pub fn parse_kitty_windows(json: &str) -> Vec<KittyWindow> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let mut windows = Vec::new();
    for os_window in value.as_array().into_iter().flatten() {
        for tab in os_window["tabs"].as_array().into_iter().flatten() {
            for window in tab["windows"].as_array().into_iter().flatten() {
                let (Some(id), Some(pid)) = (window["id"].as_u64(), window["pid"].as_u64()) else {
                    continue;
                };
                windows.push(KittyWindow {
                    id: id as u32,
                    pid: pid as u32,
                    tab_title: tab["title"].as_str().unwrap_or_default().to_owned(),
                });
            }
        }
    }
    windows
}

/// A window of `hyprctl clients -j`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Window {
    pub address: String,
    pub pid: i64,
    #[serde(default)]
    pub title: String,
}

pub fn parse_windows(json: &str) -> Vec<Window> {
    serde_json::from_str(json).unwrap_or_default()
}
