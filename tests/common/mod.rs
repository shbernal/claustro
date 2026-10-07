#![allow(dead_code)]

use std::collections::HashMap;
use std::path::PathBuf;

use claustro::live::{self, Agent, SessionFile, Source, TmuxPane};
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
    fn panes(&self) -> Vec<TmuxPane> {
        if !self.tmux {
            return Vec::new();
        }
        live::parse_panes(&std::fs::read_to_string(dir().join("panes.txt")).unwrap())
    }
    fn parents(&self) -> HashMap<u32, u32> {
        std::fs::read_to_string(dir().join("parents.txt"))
            .unwrap()
            .lines()
            .map(|line| {
                let (pid, ppid) = line.split_once(' ').unwrap();
                (pid.parse().unwrap(), ppid.parse().unwrap())
            })
            .collect()
    }
    fn transcript(&self, session_id: &str) -> Option<Transcript> {
        transcript::find(&dir().join("projects"), session_id).map(|path| transcript::read(&path))
    }
}

pub fn dir() -> PathBuf {
    PathBuf::from(FIXTURES)
}
