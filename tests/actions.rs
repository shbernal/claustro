mod common;

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::time::Duration;

use claustro::actions::{self, Outcome, Runner, Signal};
use claustro::host::{Backend, Here};
use claustro::live::{Key, Pane, Provider};
use common::Fixture;

const ALPHA: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const BRAVO: &str = "bbbbbbbb-0000-4000-8000-000000000002";
const ECHO: &str = "eeeeeeee-0000-4000-8000-000000000005";

/// Records every call. A signalled process dies after `dies_after` liveness checks.
struct Fake {
    here: Here,
    dies_after: Option<usize>,
    checks: Cell<usize>,
    cleanups: std::rc::Rc<Cell<usize>>,
    /// What `tmux list-panes` reports.
    panes: &'static str,
    log: RefCell<Vec<String>>,
}

impl Fake {
    fn new(in_tmux: bool) -> Self {
        Self::at(if in_tmux { Some(Backend::Tmux) } else { None }, "")
    }

    fn at(backend: Option<Backend>, session: &str) -> Self {
        Self {
            here: Here {
                backend,
                session: session.to_owned(),
                workspace: "w1".to_owned(),
            },
            dies_after: Some(2),
            checks: Cell::new(0),
            cleanups: Default::default(),
            panes: "%1\n%2\n",
            log: RefCell::new(Vec::new()),
        }
    }

    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
}

impl Runner for Fake {
    fn codex_cleanup(&self, _: u32, _: u64) -> Option<Box<dyn Fn() -> bool>> {
        let calls = self.cleanups.clone();
        Some(Box::new(move || {
            calls.set(calls.get() + 1);
            calls.get() >= 2
        }))
    }

    fn signal_verified(
        &self,
        pid: u32,
        signal: Signal,
        verify: impl FnOnce() -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        verify()?;
        self.signal(pid, signal)
    }

    fn available(&self, _: &str) -> bool {
        true
    }
    fn run(&self, program: &str, args: &[&str]) -> anyhow::Result<String> {
        self.log
            .borrow_mut()
            .push(format!("{program} {}", args.join(" ")));
        Ok(
            match (program, args.iter().find(|a| !a.starts_with('-')).copied()) {
                ("tmux", Some("new-window")) => "%9\n".to_owned(),
                ("tmux", Some("list-panes")) => self.panes.to_owned(),
                ("herdr", _) if args.contains(&"create") => {
                    r#"{"result":{"tab":{"tab_id":"w1:t4"},"root_pane":{"pane_id":"w1:p7"}}}"#
                        .to_owned()
                }
                _ => String::new(),
            },
        )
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
    fn here(&self) -> Here {
        self.here.clone()
    }
}

fn pane() -> Pane {
    Pane {
        backend: Backend::Tmux,
        target: "work:1.1".to_owned(),
        session: "work".to_owned(),
        title: "alpha".to_owned(),
        tab: "@1".to_owned(),
        id: "%1".to_owned(),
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
    actions::resume(
        &fake,
        &Key::claude(ALPHA),
        "alpha-01",
        Path::new("/tmp/my project"),
    )
    .unwrap();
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
    let outcome = actions::resume(
        &fake,
        &Key::claude(ALPHA),
        "alpha-01",
        Path::new("/tmp/it's here"),
    )
    .unwrap();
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
    actions::kill_with_pane(&fake, &Fixture { tmux: true }, 100, ALPHA, &pane()).unwrap();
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
    actions::kill_with_pane(&fake, &Fixture { tmux: true }, 100, ALPHA, &pane()).unwrap();
    assert!(!fake.log().iter().any(|l| l.contains("kill-pane")));
}

#[test]
fn refuses_a_pane_that_is_not_the_resolved_one_or_not_sole() {
    let fake = Fake::new(true);
    let other = Pane {
        id: "%2".to_owned(),
        ..pane()
    };
    let error =
        actions::kill_with_pane(&fake, &Fixture { tmux: true }, 100, ALPHA, &other).unwrap_err();
    assert!(error.to_string().contains("no longer in pane"), "{error}");
    let echo = Pane {
        id: "%5".to_owned(),
        session: "work".to_owned(),
        ..pane()
    };
    let error =
        actions::kill_with_pane(&fake, &Fixture { tmux: true }, 500, ECHO, &echo).unwrap_err();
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

fn zellij_pane() -> Pane {
    Pane {
        backend: Backend::Zellij,
        target: "work:2.3".to_owned(),
        session: "work".to_owned(),
        title: "api".to_owned(),
        tab: "4".to_owned(),
        id: "terminal_3".to_owned(),
        shell_pid: 30,
        sole: true,
    }
}

#[test]
fn jumps_within_zellij_across_tabs_and_sessions() {
    let fake = Fake::at(Some(Backend::Zellij), "work");
    actions::jump(&fake, &zellij_pane()).unwrap();
    assert_eq!(
        fake.log(),
        [
            "zellij action go-to-tab-by-id 4",
            "zellij action focus-pane-id terminal_3"
        ]
    );
    let fake = Fake::at(Some(Backend::Zellij), "other");
    actions::jump(&fake, &zellij_pane()).unwrap();
    assert_eq!(
        fake.log(),
        ["zellij action switch-session work --pane-id terminal_3"]
    );
}

#[test]
fn attaching_is_printed_outside_and_only_shown_inside_another_multiplexer() {
    let outside = actions::jump(&Fake::at(None, ""), &zellij_pane()).unwrap();
    assert_eq!(outside, Outcome::Exit("zellij attach work".to_owned()));
    let fake = Fake::new(true);
    let inside = actions::jump(&fake, &zellij_pane()).unwrap();
    assert!(
        matches!(&inside, Outcome::Done(text) if text.contains("from another terminal: zellij attach work")),
        "{inside:?}"
    );
    assert!(fake.log().is_empty());
}

#[test]
fn jumps_to_a_kitty_or_terminal_window_from_anywhere() {
    let fake = Fake::new(true);
    let kitty = Pane {
        backend: Backend::Kitty,
        session: "unix:/tmp/kitty-7".to_owned(),
        id: "7".to_owned(),
        ..zellij_pane()
    };
    actions::jump(&fake, &kitty).unwrap();
    let window = Pane {
        backend: Backend::Window,
        session: String::new(),
        id: "0x5a1".to_owned(),
        ..zellij_pane()
    };
    actions::jump(&fake, &window).unwrap();
    assert_eq!(
        fake.log(),
        [
            "kitty @ --to unix:/tmp/kitty-7 focus-window --match id:7",
            "hyprctl dispatch focuswindow address:0x5a1"
        ]
    );
}

#[test]
fn resumes_in_a_new_zellij_herdr_or_kitty_tab() {
    let cwd = Path::new("/tmp/project");
    let zellij = Fake::at(Some(Backend::Zellij), "work");
    actions::resume(&zellij, &Key::claude(ALPHA), "alpha-01", cwd).unwrap();
    let herdr = Fake::at(Some(Backend::Herdr), "");
    actions::resume(&herdr, &Key::claude(ALPHA), "alpha-01", cwd).unwrap();
    let kitty = Fake::at(Some(Backend::Kitty), "unix:/tmp/kitty-7");
    actions::resume(&kitty, &Key::claude(ALPHA), "alpha-01", cwd).unwrap();
    assert_eq!(
        zellij.log(),
        [format!(
            "zellij action new-tab -n alpha-01 -c /tmp/project -- claude --resume {ALPHA}"
        )]
    );
    assert_eq!(
        herdr.log(),
        [
            "herdr tab create --cwd /tmp/project --label alpha-01 --workspace w1".to_owned(),
            format!("herdr pane run w1:p7 claude --resume {ALPHA}"),
            "herdr tab focus w1:t4".to_owned(),
        ]
    );
    assert_eq!(
        kitty.log(),
        [format!(
            "kitty @ --to unix:/tmp/kitty-7 launch --type=tab --cwd /tmp/project --tab-title alpha-01 claude --resume {ALPHA}"
        )]
    );
}

#[test]
fn codex_jump_checks_the_current_host() {
    use claustro::{live, tui};
    let mut source = common::Mixed {
        claude_down: true,
        ..Default::default()
    };
    let row = live::scan(&source).sessions.pop().unwrap();
    let action = tui::Action::Jump {
        key: row.key,
        pid: row.pid,
        pane: row.pane.unwrap(),
    };
    let fake = Fake::new(true);
    tui::act(&fake, &source, &action).unwrap();
    source.exited = true;
    assert!(tui::act(&fake, &source, &action).is_err());
    assert_eq!(fake.log(), ["tmux switch-client -t %1"]);
}

#[test]
fn resume_exact_codex_thread() {
    let key = Key {
        provider: Provider::Codex,
        session_id: ALPHA.into(),
    };
    let cwd = Path::new("/tmp/it's here");
    for backend in [
        Backend::Tmux,
        Backend::Zellij,
        Backend::Herdr,
        Backend::Kitty,
    ] {
        let fake = Fake::at(Some(backend), "");
        actions::resume(&fake, &key, "thread", cwd).unwrap();
        assert!(fake.log().iter().any(|l| l.contains("/tmp/it's here")));
        assert!(
            fake.log()
                .iter()
                .any(|l| l.ends_with(&format!("codex resume {ALPHA}")))
        );
    }
    let fake = Fake::new(false);
    let outcome = actions::resume(&fake, &key, "thread", cwd).unwrap();
    let expected = if cfg!(windows) {
        format!("Set-Location -LiteralPath '/tmp/it''s here'; codex resume '{ALPHA}'")
    } else {
        format!(r"cd '/tmp/it'\''s here' && codex resume {ALPHA}")
    };
    assert_eq!(outcome, Outcome::Exit(expected));
    let fake = Fake::new(true);
    let mut source = common::Mixed {
        codex_down: true,
        ..Default::default()
    };
    assert!(actions::revisit(&fake, &source, &key, "thread", cwd).is_err());
    source.codex_down = false;
    actions::revisit(&fake, &source, &key, "thread", cwd).unwrap();
    assert_eq!(fake.log(), ["tmux switch-client -t %1"]);
}

fn codex_key() -> Key {
    Key {
        provider: Provider::Codex,
        session_id: ALPHA.into(),
    }
}

#[test]
fn refuses_stale_or_ambiguous_codex_targets() {
    let fake = Fake::new(true);
    for source in [
        common::Mixed {
            shared: true,
            ..Default::default()
        },
        common::Mixed {
            exited: true,
            ..Default::default()
        },
        common::Mixed {
            codex_down: true,
            ..Default::default()
        },
    ] {
        assert!(actions::stop_writer(&fake, &source, &codex_key(), 100, 123, None).is_err());
    }
    let source = common::Mixed::default();
    for (key, pid, ticks) in [
        (Key::claude(ALPHA), 100, 123),
        (codex_key(), 101, 123),
        (codex_key(), 100, 124),
        (
            Key {
                provider: Provider::Codex,
                session_id: BRAVO.into(),
            },
            100,
            123,
        ),
    ] {
        assert!(actions::stop_writer(&fake, &source, &key, pid, ticks, None).is_err());
    }
    for shown in [
        Pane {
            id: "%9".into(),
            ..pane()
        },
        Pane {
            shell_pid: 11,
            ..pane()
        },
        Pane {
            sole: false,
            ..pane()
        },
    ] {
        assert!(
            actions::stop_writer(&fake, &source, &codex_key(), 100, 123, Some(&shown)).is_err()
        );
    }
    assert!(fake.log().is_empty());
}

#[test]
fn codex_rechecks_before_escalating() {
    for dies in [None, Some(31)] {
        let mut fake = Fake::new(true);
        fake.dies_after = dies;
        let source = common::Mixed {
            switch_on_retry: true,
            ..Default::default()
        };
        let result = actions::stop_writer(&fake, &source, &codex_key(), 100, 123, None);
        assert_eq!(source.scans.get(), 2);
        assert_eq!(result.is_ok(), dies.is_some());
        assert_eq!(fake.cleanups.get(), if dies.is_some() { 2 } else { 0 });
        assert_eq!(
            fake.log()
                .iter()
                .filter(|l| *l != "sleep")
                .collect::<Vec<_>>(),
            ["Term 100"]
        );
    }
    let mut fake = Fake::new(true);
    fake.dies_after = Some(32);
    let source = common::Mixed::default();
    actions::stop_writer(&fake, &source, &codex_key(), 100, 123, None).unwrap();
    assert_eq!(source.scans.get(), 2);
    assert!(fake.log().contains(&"Kill 100".into()));
}

#[test]
fn codex_only_closes_the_same_empty_shell() {
    for emptied in [true, false] {
        let fake = Fake::new(true);
        let source = common::Mixed {
            emptied,
            ..Default::default()
        };
        actions::stop_writer(&fake, &source, &codex_key(), 100, 123, Some(&pane())).unwrap();
        assert_eq!(fake.cleanups.get(), 2);
        assert_eq!(fake.log().contains(&"tmux kill-pane -t %1".into()), emptied);
    }
}

#[test]
fn herdr_retries_only_the_original_busy_shell() {
    for (busy_scans, moved, close) in [(2, false, true), (99, false, false), (1, true, false)] {
        let fake = Fake::new(false);
        let source = common::Mixed {
            herdr: true,
            emptied: true,
            busy_scans,
            moved,
            ..Default::default()
        };
        let shown = Pane {
            backend: Backend::Herdr,
            id: "w1:p1".into(),
            session: String::new(),
            ..pane()
        };
        actions::stop_writer(&fake, &source, &codex_key(), 100, 123, Some(&shown)).unwrap();
        assert_eq!(fake.log().contains(&"herdr pane close w1:p1".into()), close);
        if moved {
            assert_eq!(source.tables.get(), 2);
        }
    }
}

#[test]
fn resume_grok_by_uuid_only() {
    let mut key = Key {
        provider: Provider::Grok,
        session_id: ALPHA.into(),
    };
    let fake = Fake::new(true);
    let cwd = Path::new("/tmp/project");
    actions::resume(&fake, &key, "example", cwd).unwrap();
    assert!(fake.log()[0].ends_with(&format!("grok --resume {ALPHA}")));
    key.session_id = "--continue".into();
    assert!(actions::resume(&fake, &key, "example", cwd).is_err());
}

#[test]
fn grok_rechecks_ownership_before_escalation() {
    let key = Key {
        provider: Provider::Grok,
        session_id: ALPHA.into(),
    };
    let mut fake = Fake::new(true);
    fake.dies_after = None;
    let mut source = common::Mixed {
        include_grok: true,
        shared: true,
        ..Default::default()
    };
    assert!(actions::stop_writer(&fake, &source, &key, 100, 123, None).is_err());
    assert!(fake.log().is_empty());
    source.shared = false;
    source.scans.set(0);
    source.switch_on_retry = true;
    assert!(actions::stop_writer(&fake, &source, &key, 100, 123, None).is_err());
    assert_eq!(source.scans.get(), 2);
    assert_eq!(
        fake.log()
            .iter()
            .filter(|l| *l != "sleep")
            .collect::<Vec<_>>(),
        ["Term 100"]
    );
    assert_eq!(fake.cleanups.get(), 0);
}
