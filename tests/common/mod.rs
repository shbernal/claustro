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
