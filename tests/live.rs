mod common;

use claustro::live::{self, Kind, Status};
use common::{Fixture, dir};

fn by_name<'a>(sessions: &'a [live::LiveSession], name: &str) -> &'a live::LiveSession {
    sessions.iter().find(|s| s.name == name).unwrap()
}

#[test]
fn pane_from_the_session_file_field() {
    let sessions = live::load(&Fixture { tmux: true }).unwrap();
    let pane = by_name(&sessions, "alpha-01").pane.as_ref().unwrap();
    assert_eq!(pane.pane_id, "%1");
    assert_eq!(pane.target, "work:1.1");
    assert_eq!(pane.window_name, "alpha");
    assert!(pane.sole);
}

#[test]
fn pane_by_pid_walk() {
    let sessions = live::load(&Fixture { tmux: true }).unwrap();
    let pane = by_name(&sessions, "bravo-02").pane.as_ref().unwrap();
    assert_eq!(pane.pane_id, "%2");
    assert_eq!(pane.shell_pid, 20);
    // Claude runs under an intermediate process, not straight under the shell.
    assert!(!pane.sole);
}

#[test]
fn a_wrong_field_loses_to_the_pid_walk() {
    let sessions = live::load(&Fixture { tmux: true }).unwrap();
    let pane = by_name(&sessions, "echo-05").pane.as_ref().unwrap();
    assert_eq!(pane.pane_id, "%5");
    // The pane's shell runs another process besides Claude.
    assert!(!pane.sole);
}

#[test]
fn no_tmux() {
    let sessions = live::load(&Fixture { tmux: false }).unwrap();
    assert_eq!(sessions.len(), 5);
    assert!(sessions.iter().all(|s| s.pane.is_none()));
}

#[test]
fn stale_session_file_is_ignored() {
    let sessions = live::load(&Fixture { tmux: true }).unwrap();
    let delta = by_name(&sessions, "delta-04");
    assert_eq!(delta.pane, None);
    assert_eq!(delta.version, None);
    assert_eq!(delta.active_at, delta.started_at);
}

#[test]
fn unknown_values_load() {
    let sessions = live::load(&Fixture { tmux: true }).unwrap();
    let charlie = by_name(&sessions, "charlie-03");
    assert_eq!(charlie.status, Status::Unknown);
    assert_eq!(charlie.kind, Kind::Unknown);
    assert_eq!(charlie.pane, None);
    assert_eq!(charlie.transcript, None);
}

#[test]
fn transcript_summary() {
    let sessions = live::load(&Fixture { tmux: true }).unwrap();
    let alpha = by_name(&sessions, "alpha-01");
    let t = alpha.transcript.as_ref().unwrap();
    assert_eq!(t.title.as_deref(), Some("Parsing proc stat files"));
    assert_eq!(t.last_prompt.as_deref(), Some("And the ppid field?"));
    assert_eq!(
        t.last_answer.as_deref(),
        Some("The ppid is the fourth field, after the command name in parentheses.")
    );
    let echo = by_name(&sessions, "echo-05").transcript.as_ref().unwrap();
    assert!(echo.title.is_none() && echo.last_answer.is_none());
}

#[test]
fn sorted_by_activity() {
    let touch = |path: &str, secs: u64| {
        let file = std::fs::File::options()
            .append(true)
            .open(dir().join(path))
            .unwrap();
        file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs))
            .unwrap();
    };
    touch(
        "projects/-tmp-alpha/aaaaaaaa-0000-4000-8000-000000000001.jsonl",
        1_790_000_050,
    );
    touch(
        "projects/-tmp-echo/eeeeeeee-0000-4000-8000-000000000005.jsonl",
        1_800_000_000,
    );
    let sessions = live::load(&Fixture { tmux: true }).unwrap();
    let names: Vec<&str> = sessions.iter().map(|s| s.name.as_str()).collect();
    // echo: transcript mtime; alpha: session file update; then by start time.
    assert_eq!(
        names,
        ["echo-05", "alpha-01", "delta-04", "charlie-03", "bravo-02"]
    );
}

#[test]
fn reads_parents_from_the_process_table() {
    let parents = live::Source::parents(&live::Machine::default());
    let me = std::process::id();
    assert!(parents.contains_key(&me));
}
