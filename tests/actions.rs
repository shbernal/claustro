mod common;

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::time::Duration;

use claustro::actions::{self, Outcome, Runner, Signal};
use claustro::live::Pane;
use common::Fixture;

const ALPHA: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const BRAVO: &str = "bbbbbbbb-0000-4000-8000-000000000002";
const ECHO: &str = "eeeeeeee-0000-4000-8000-000000000005";

/// Records every call. A signalled process dies after `dies_after` liveness checks.
struct Fake {
    in_tmux: bool,
    dies_after: Option<usize>,
    checks: Cell<usize>,
    /// What `tmux list-panes` reports.
    panes: &'static str,
    log: RefCell<Vec<String>>,
}

impl Fake {
    fn new(in_tmux: bool) -> Self {
        Self {
            in_tmux,
            dies_after: Some(2),
            checks: Cell::new(0),
            panes: "%1\n%2\n",
            log: RefCell::new(Vec::new()),
        }
    }

    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
}

impl Runner for Fake {
    fn tmux(&self, args: &[&str]) -> anyhow::Result<String> {
        self.log
            .borrow_mut()
            .push(format!("tmux {}", args.join(" ")));
        Ok(match args[0] {
            "new-window" => "%9\n".to_owned(),
            "list-panes" => self.panes.to_owned(),
            _ => String::new(),
        })
    }
    fn signal(&self, pid: u32, signal: Signal) -> anyhow::Result<()> {
        self.log.borrow_mut().push(format!("{signal:?} {pid}"));
        Ok(())
    }
    fn alive(&self, _pid: u32) -> bool {
        self.checks.set(self.checks.get() + 1);
        self.dies_after.is_none_or(|n| self.checks.get() <= n)
    }
    fn sleep(&self, _duration: Duration) {
        self.log.borrow_mut().push("sleep".to_owned());
    }
    fn in_tmux(&self) -> bool {
        self.in_tmux
    }
}

fn pane() -> Pane {
    Pane {
        target: "work:1.1".to_owned(),
        session_name: "work".to_owned(),
        window_index: 1,
        window_name: "alpha".to_owned(),
        pane_id: "%1".to_owned(),
        shell_pid: 10,
        sole: true,
    }
}

#[test]
fn jumps_inside_tmux() {
    let fake = Fake::new(true);
    let outcome = actions::jump(&fake, &pane()).unwrap();
    assert!(matches!(outcome, Outcome::Done(_)));
    assert_eq!(fake.log(), ["tmux switch-client -t %1"]);
}

#[test]
fn prints_the_attach_command_outside_tmux() {
    let fake = Fake::new(false);
    let outcome = actions::jump(&fake, &pane()).unwrap();
    assert_eq!(
        outcome,
        Outcome::Exit(
            r"tmux attach -t work \; select-window -t %1 \; select-pane -t %1".to_owned()
        )
    );
    assert!(fake.log().is_empty());
}

#[test]
fn resumes_in_a_new_window() {
    let fake = Fake::new(true);
    actions::resume(&fake, ALPHA, "alpha-01", Path::new("/tmp/my project")).unwrap();
    assert_eq!(
        fake.log(),
        [
            format!(
                "tmux new-window -P -F #{{pane_id}} -c /tmp/my project -n alpha-01 claude --resume {ALPHA}"
            ),
            "tmux switch-client -t %9".to_owned(),
        ]
    );
}

#[test]
fn prints_the_resume_command_outside_tmux() {
    let fake = Fake::new(false);
    let outcome = actions::resume(&fake, ALPHA, "alpha-01", Path::new("/tmp/it's here")).unwrap();
    let expected = if cfg!(windows) {
        format!("Set-Location -LiteralPath '/tmp/it''s here'; claude --resume '{ALPHA}'")
    } else {
        format!("cd '/tmp/it'\\''s here' && claude --resume {ALPHA}")
    };
    assert_eq!(outcome, Outcome::Exit(expected));
}

#[test]
fn kills_with_sigterm() {
    let fake = Fake::new(true);
    actions::kill(&fake, &Fixture { tmux: true }, 100, ALPHA).unwrap();
    assert_eq!(fake.log(), ["Term 100", "sleep", "sleep"]);
}

#[test]
fn escalates_to_sigkill_after_the_grace_period() {
    let fake = Fake {
        dies_after: None,
        ..Fake::new(true)
    };
    let outcome = actions::kill(&fake, &Fixture { tmux: true }, 100, ALPHA).unwrap();
    assert!(matches!(outcome, Outcome::Done(text) if text.contains("SIGKILL")));
    let log = fake.log();
    assert_eq!(log.first().unwrap(), "Term 100");
    assert_eq!(log.last().unwrap(), "Kill 100");
    assert_eq!(log.iter().filter(|l| *l == "sleep").count(), 30);
}

#[test]
fn refuses_a_reused_or_dead_pid() {
    let fake = Fake::new(true);
    let error = actions::kill(&fake, &Fixture { tmux: true }, 100, BRAVO).unwrap_err();
    assert!(error.to_string().contains("another session"), "{error}");
    let error = actions::kill(&fake, &Fixture { tmux: true }, 999, ALPHA).unwrap_err();
    assert!(error.to_string().contains("no longer running"), "{error}");
    assert!(fake.log().is_empty());
}

#[test]
fn kills_the_process_then_its_pane() {
    let fake = Fake::new(true);
    actions::kill_with_pane(&fake, &Fixture { tmux: true }, 100, ALPHA, "%1").unwrap();
    assert_eq!(
        fake.log(),
        [
            "Term 100",
            "sleep",
            "sleep",
            "tmux list-panes -a -F #{pane_id}",
            "tmux kill-pane -t %1"
        ]
    );
}

#[test]
fn a_pane_that_closed_with_claude_is_not_killed_again() {
    let fake = Fake {
        panes: "%2\n",
        ..Fake::new(true)
    };
    actions::kill_with_pane(&fake, &Fixture { tmux: true }, 100, ALPHA, "%1").unwrap();
    assert!(!fake.log().iter().any(|l| l.contains("kill-pane")));
}

#[test]
fn refuses_a_pane_that_is_not_the_resolved_one_or_not_sole() {
    let fake = Fake::new(true);
    let error =
        actions::kill_with_pane(&fake, &Fixture { tmux: true }, 100, ALPHA, "%2").unwrap_err();
    assert!(error.to_string().contains("no longer in pane"), "{error}");
    let error =
        actions::kill_with_pane(&fake, &Fixture { tmux: true }, 500, ECHO, "%5").unwrap_err();
    assert!(error.to_string().contains("other processes"), "{error}");
    assert!(fake.log().is_empty());
}

#[test]
fn the_system_runner_terminates_a_real_process() {
    use claustro::actions::System;
    let mut child = if cfg!(windows) {
        std::process::Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
    } else {
        std::process::Command::new("sleep").arg("60").spawn()
    }
    .unwrap();
    let pid = child.id();
    assert!(System.alive(pid));
    System.signal(pid, Signal::Term).unwrap();
    // Unreaped, the child stays a zombie, which `alive` counts as dead.
    let dead = (0..50).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        !System.alive(pid)
    });
    let _ = child.kill();
    let _ = child.wait();
    assert!(dead, "pid {pid} survived SIGTERM");
}
