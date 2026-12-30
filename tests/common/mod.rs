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
    pub include_grok: bool,
    pub exited: bool,
    pub shared: bool,
    pub switch_on_retry: bool,
    pub scans: std::cell::Cell<usize>,
    pub emptied: bool,
    pub herdr: bool,
    pub busy_scans: usize,
    pub moved: bool,
    pub tables: std::cell::Cell<usize>,
}

impl Source for Mixed {
    fn agents(&self) -> anyhow::Result<Vec<Agent>> {
        if self.claude_down {
            anyhow::bail!("missing Claude")
        }
        Fixture { tmux: true }.agents()
    }
    fn grok(&self) -> anyhow::Result<Vec<live::LiveSession>> {
        if !self.include_grok {
            return Ok(vec![]);
        }
        let mut rows = self.codex()?;
        for row in &mut rows {
            row.key.provider = live::Provider::Grok;
            row.name = "grok-session".into();
        }
        Ok(rows)
    }
    fn codex(&self) -> anyhow::Result<Vec<live::LiveSession>> {
        self.scans.set(self.scans.get() + 1);
        if self.switch_on_retry && self.scans.get() > 1 {
            return Ok(vec![]);
        }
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
        self.tables.set(self.tables.get() + 1);
        let mut table = Fixture { tmux: true }.processes();
        if self.herdr {
            table.get_mut(&9).unwrap().name = "herdr".into();
        }
        if self.emptied && self.tables.get() > 1 {
            table.remove(&100);
            if self.tables.get() - 1 <= self.busy_scans {
                table.extend(processes("101 10 prompt"));
            }
        }
        table
    }
    fn environ(&self, pid: u32) -> HashMap<String, String> {
        let id = if self.moved && pid == 10 {
            "w2:p3"
        } else {
            "w1:p1"
        };
        HashMap::from([("HERDR_PANE_ID".into(), id.into())])
    }
    fn query(&self, p: &str, a: &[&str]) -> Option<String> {
        if self.herdr && a.ends_with(&["pane", "list"]) {
            return Some(include_str!("../fixtures/hosts/herdr-panes.json").into());
        }
        Fixture { tmux: true }.query(p, a)
    }
    fn transcript(&self, id: &str) -> Option<Transcript> {
        Fixture { tmux: true }.transcript(id)
    }
}
