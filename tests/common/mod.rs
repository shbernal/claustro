#![allow(dead_code)]

use std::collections::HashMap;
use std::path::PathBuf;

use claustro::host::Process;
use claustro::live::{self, Agent, SessionFile, Source};
use claustro::transcript::{self, Transcript};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/claude");

pub struct Fixture {
    pub tmux: bool,
}

impl Source for Fixture {
    fn agents(&self) -> anyhow::Result<Vec<Agent>> {
        live::parse_agents(&std::fs::read_to_string(dir().join("agents.json"))?)
    }
    fn session_file(&self, pid: u32) -> Option<SessionFile> {
        live::read_session_file(&dir().join("sessions"), pid)
    }
    fn processes(&self) -> HashMap<u32, Process> {
        processes(&std::fs::read_to_string(dir().join("processes.txt")).unwrap())
    }
    fn environ(&self, _pid: u32) -> HashMap<String, String> {
        HashMap::new()
    }
    fn query(&self, program: &str, _args: &[&str]) -> Option<String> {
        (program == "tmux" && self.tmux)
            .then(|| std::fs::read_to_string(dir().join("panes.txt")).unwrap())
    }
    fn transcript(&self, session_id: &str) -> Option<Transcript> {
        transcript::find(&dir().join("projects"), session_id).map(|path| transcript::read(&path))
    }
}

/// Lines of `<pid> <ppid> <name>`.
pub fn processes(text: &str) -> HashMap<u32, Process> {
    text.lines()
        .map(|line| {
            let mut fields = line.splitn(3, ' ');
            let pid = fields.next().unwrap().parse().unwrap();
            let parent = fields.next().unwrap().parse().ok();
            let name = fields.next().unwrap_or_default().to_owned();
            (pid, Process { parent, name })
        })
        .collect()
}

pub fn dir() -> PathBuf {
    PathBuf::from(FIXTURES)
}

#[derive(Default)]
pub struct Mixed {
    pub claude_down: bool,
    pub codex_down: bool,
    pub exited: bool,
    pub shared: bool,
}

impl Source for Mixed {
    fn agents(&self) -> anyhow::Result<Vec<Agent>> {
        if self.claude_down {
            anyhow::bail!("missing Claude")
        }
        Fixture { tmux: true }.agents()
    }
    fn codex(&self) -> anyhow::Result<Vec<live::LiveSession>> {
        if self.codex_down {
            anyhow::bail!("missing locks")
        }
        if self.exited {
            return Ok(vec![]);
        }
        let mut row = live::load(&Fixture { tmux: true })?
            .into_iter()
            .find(|s| s.pid == 100)
            .unwrap();
        row.key.provider = live::Provider::Codex;
        row.name = "codex-thread".into();
        row.pane = None;
        row.writer = Some(live::Writer {
            exclusive: !self.shared,
            start_ticks: 123,
        });
        Ok(vec![row])
    }
    fn summary(&self, key: &live::Key) -> Option<Transcript> {
        self.transcript(&key.session_id)
    }
    fn session_file(&self, pid: u32) -> Option<SessionFile> {
        Fixture { tmux: true }.session_file(pid)
    }
    fn processes(&self) -> HashMap<u32, Process> {
        Fixture { tmux: true }.processes()
    }
    fn environ(&self, _: u32) -> HashMap<String, String> {
        HashMap::new()
    }
    fn query(&self, p: &str, a: &[&str]) -> Option<String> {
        Fixture { tmux: true }.query(p, a)
    }
    fn transcript(&self, id: &str) -> Option<Transcript> {
        Fixture { tmux: true }.transcript(id)
    }
}
