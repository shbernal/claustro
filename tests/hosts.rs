mod common;

use std::collections::HashMap;
use std::path::PathBuf;

use claustro::host::{self, Backend, Here, HostKind, Process};
use claustro::live::{self, Agent, LiveSession, SessionFile, Source};
use claustro::transcript::Transcript;

/// A machine running Claude under every kind of host, from `tests/fixtures/hosts/`.
struct Hosts;

fn dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/hosts"))
}

fn read(name: &str) -> String {
    std::fs::read_to_string(dir().join(name)).unwrap()
}

impl Source for Hosts {
    fn agents(&self) -> anyhow::Result<Vec<Agent>> {
        live::parse_agents(&read("agents.json"))
    }
    fn session_file(&self, _pid: u32) -> Option<SessionFile> {
        None
    }
    fn processes(&self) -> HashMap<u32, Process> {
        common::processes(&read("processes.txt"))
    }
    fn environ(&self, pid: u32) -> HashMap<String, String> {
        read("environ.txt")
            .lines()
            .filter_map(|line| {
                let (owner, pair) = line.split_once(' ')?;
                let (key, value) = pair.split_once('=')?;
                (owner == pid.to_string()).then(|| (key.to_owned(), value.to_owned()))
            })
            .collect()
    }
    fn query(&self, program: &str, args: &[&str]) -> Option<String> {
        let file = match (program, args) {
            ("tmux", _) => "tmux-panes.txt",
            ("zellij", ["-s", "work", ..]) => "zellij-panes.json",
            ("herdr", [.., "agent", "list"]) => "herdr-agents.json",
            ("herdr", [.., "pane", "list"]) => "herdr-panes.json",
            ("herdr", [.., "workspace", "list"]) => "herdr-workspaces.json",
            ("kitty", ["@", "--to", "unix:/tmp/kitty-7", "ls"]) => "kitty-ls.json",
            ("hyprctl", _) => "hyprctl-clients.json",
            _ => return None,
        };
        Some(read(file))
    }
    fn transcript(&self, _session_id: &str) -> Option<Transcript> {
        None
    }
}

fn load() -> Vec<LiveSession> {
    live::load(&Hosts).unwrap()
}

fn by_name<'a>(sessions: &'a [LiveSession], name: &str) -> &'a LiveSession {
    sessions.iter().find(|s| s.name == name).unwrap()
}

#[test]
fn classifies_process_names() {
    assert_eq!(host::classify("tmux: server"), Some(HostKind::Tmux));
    assert_eq!(
        host::classify("WindowsTerminal.exe"),
        Some(HostKind::Terminal)
    );
    assert_eq!(
        host::classify("Code Helper (Plugin)"),
        Some(HostKind::Editor)
    );
    assert_eq!(host::classify("bash"), None);
}

#[test]
fn zellij_pane_from_the_environment() {
    let sessions = load();
    let s = by_name(&sessions, "zellij-01");
    let pane = s.pane.as_ref().unwrap();
    assert_eq!(pane.backend, Backend::Zellij);
    assert_eq!(pane.target, "work:2.3");
    assert_eq!(pane.id, "terminal_3");
    assert_eq!(pane.tab, "4");
    assert_eq!(pane.title, "api");
    assert!(pane.closable());
    assert_eq!(s.host.as_deref(), Some("zellij"));
}

#[test]
fn herdr_pane_by_session_id_then_by_pane_id() {
    let sessions = load();
    // The environment's pane id is stale (the pane moved); the session id still matches.
    let pane = by_name(&sessions, "herdr-02").pane.as_ref().unwrap();
    assert_eq!(pane.backend, Backend::Herdr);
    assert_eq!((pane.id.as_str(), pane.session.as_str()), ("w2:p3", ""));
    assert_eq!(pane.title, "backend");
    // Not seen as an agent: found by its pane id; it runs cargo too.
    let pane = by_name(&sessions, "herdr-03").pane.as_ref().unwrap();
    assert_eq!(pane.id, "w1:p1");
    assert!(!pane.closable());
}

#[test]
fn kitty_window_through_its_socket() {
    let sessions = load();
    let pane = by_name(&sessions, "kitty-04").pane.as_ref().unwrap();
    assert_eq!(pane.backend, Backend::Kitty);
    assert_eq!(pane.target, "kitty:7");
    assert_eq!(pane.session, "unix:/tmp/kitty-7");
    assert_eq!(pane.title, "kitty-tab");
}

#[test]
fn a_terminal_window_through_hyprland_only_when_it_is_the_only_one() {
    let sessions = load();
    let pane = by_name(&sessions, "alacritty-05").pane.as_ref().unwrap();
    assert_eq!(pane.backend, Backend::Window);
    assert_eq!(pane.id, "0x5a1");
    assert!(pane.sole && !pane.closable());
    let ghostty = by_name(&sessions, "ghostty-06");
    assert_eq!(ghostty.pane, None);
    assert_eq!(ghostty.place(), "ghostty");
}

#[test]
fn hosts_claustro_cannot_drive_are_labelled() {
    let sessions = load();
    assert_eq!(by_name(&sessions, "code-07").place(), "code");
    assert_eq!(by_name(&sessions, "bg-09").place(), "-");
}

#[test]
fn the_nearest_host_wins_over_leaked_variables() {
    // tmux started from a zellij pane passes ZELLIJ_* on to its own panes.
    let sessions = load();
    let pane = by_name(&sessions, "nested-08").pane.as_ref().unwrap();
    assert_eq!(pane.backend, Backend::Tmux);
    assert_eq!(pane.id, "%1");
}

#[test]
fn here_follows_claustros_own_ancestry() {
    let me = std::process::id();
    let table = |host: &str| {
        HashMap::from([
            (
                me,
                Process {
                    parent: Some(5),
                    name: "claustro".to_owned(),
                },
            ),
            (
                5,
                Process {
                    parent: Some(6),
                    name: "bash".to_owned(),
                },
            ),
            (
                6,
                Process {
                    parent: Some(1),
                    name: host.to_owned(),
                },
            ),
        ])
    };
    let env = |key: &str| {
        let value = match key {
            "TMUX" => "/tmp/tmux-1000/default,1,0",
            "ZELLIJ_SESSION_NAME" => "work",
            "HERDR_SESSION" => "default",
            "HERDR_WORKSPACE_ID" => "w2",
            _ => return None,
        };
        Some(value.to_owned())
    };
    assert!(Here::find(&table("tmux: server"), env).is(Backend::Tmux));
    let zellij = Here::find(&table("zellij"), env);
    assert_eq!(
        (zellij.backend, zellij.session.as_str()),
        (Some(Backend::Zellij), "work")
    );
    let herdr = Here::find(&table("herdr"), env);
    assert_eq!(
        (
            herdr.backend,
            herdr.session.as_str(),
            herdr.workspace.as_str()
        ),
        (Some(Backend::Herdr), "", "w2")
    );
    // kitty without a remote control socket, and a plain terminal: nowhere to open tabs.
    assert_eq!(Here::find(&table("kitty"), env), Here::default());
    assert_eq!(Here::find(&table("alacritty"), env), Here::default());
}
