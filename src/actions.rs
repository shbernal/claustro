//! Acting on sessions: jump to a pane, resume a parked session, kill a Claude process
//! or its pane. Every side effect goes through a `Runner`, so tests use a fake.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, bail};

use crate::live::{self, LiveSession, Pane, Source};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Term,
    Kill,
}

pub trait Runner {
    /// Runs tmux and returns its stdout.
    fn tmux(&self, args: &[&str]) -> anyhow::Result<String>;
    fn signal(&self, pid: u32, signal: Signal) -> anyhow::Result<()>;
    /// The process exists and is not a zombie.
    fn alive(&self, pid: u32) -> bool;
    fn sleep(&self, duration: Duration);
    /// claustro runs inside a tmux client.
    fn in_tmux(&self) -> bool;
}

/// This machine.
pub struct System;

impl Runner for System {
    fn tmux(&self, args: &[&str]) -> anyhow::Result<String> {
        let output = Command::new("tmux")
            .args(args)
            .output()
            .context("running tmux")?;
        if !output.status.success() {
            bail!(
                "tmux {}: {}",
                args.first().unwrap_or(&""),
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn signal(&self, pid: u32, signal: Signal) -> anyhow::Result<()> {
        let system = crate::live::processes(Some(pid));
        let Some(process) = system
            .as_ref()
            .and_then(|s| s.process(sysinfo::Pid::from_u32(pid)))
        else {
            bail!("pid {pid} is not running");
        };
        // Windows has no SIGTERM: a terminate request there is a hard kill.
        let sent = match signal {
            Signal::Term => process
                .kill_with(sysinfo::Signal::Term)
                .unwrap_or_else(|| process.kill()),
            Signal::Kill => process.kill(),
        };
        if !sent {
            bail!("could not send {signal:?} to pid {pid}");
        }
        Ok(())
    }

    fn alive(&self, pid: u32) -> bool {
        // A zombie is dead for our purpose.
        crate::live::processes(Some(pid))
            .as_ref()
            .and_then(|s| s.process(sysinfo::Pid::from_u32(pid)))
            .is_some_and(|p| {
                !matches!(
                    p.status(),
                    sysinfo::ProcessStatus::Zombie | sysinfo::ProcessStatus::Dead
                )
            })
    }

    fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }

    fn in_tmux(&self) -> bool {
        std::env::var_os("TMUX").is_some_and(|v| !v.is_empty())
    }
}

/// What an action leaves for the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Done; show this message.
    Done(String),
    /// Leave the TUI and print this for the user to run.
    Exit(String),
}

/// How long a SIGTERMed Claude gets before SIGKILL.
pub const GRACE: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(100);

pub fn jump(runner: &impl Runner, pane: &Pane) -> anyhow::Result<Outcome> {
    if runner.in_tmux() {
        runner.tmux(&["switch-client", "-t", &pane.pane_id])?;
        return Ok(Outcome::Done(format!("jumped to {}", pane.target)));
    }
    Ok(Outcome::Exit(format!(
        "tmux attach -t {} \\; select-window -t {id} \\; select-pane -t {id}",
        shell_quote(&pane.session_name),
        id = pane.pane_id
    )))
}

/// Opens `claude --resume` in a new tmux window in `cwd`, named `name`, and switches to it.
pub fn resume(
    runner: &impl Runner,
    session_id: &str,
    name: &str,
    cwd: &Path,
) -> anyhow::Result<Outcome> {
    let command = format!("claude --resume {}", shell_quote(session_id));
    if !runner.in_tmux() {
        return Ok(Outcome::Exit(resume_outside_tmux(session_id, cwd)));
    }
    let cwd = cwd.to_string_lossy();
    let pane_id = runner.tmux(&[
        "new-window",
        "-P",
        "-F",
        "#{pane_id}",
        "-c",
        &cwd,
        "-n",
        name,
        &command,
    ])?;
    let pane_id = pane_id.trim();
    // The window exists either way; a failed switch only means staying here.
    Ok(Outcome::Done(
        match runner.tmux(&["switch-client", "-t", pane_id]) {
            Ok(_) => format!("resumed {name} in a new window"),
            Err(error) => {
                format!("resumed {name} in window {pane_id}, but could not switch: {error:#}")
            }
        },
    ))
}

/// The running session for `pid`, re-read now; refuses when the pid no longer belongs to
/// `session_id` (it exited, and the pid may have been reused).
pub fn verify(source: &impl Source, pid: u32, session_id: &str) -> anyhow::Result<LiveSession> {
    let sessions = live::load(source)?;
    match sessions.into_iter().find(|s| s.pid == pid) {
        Some(session) if session.session_id == session_id => Ok(session),
        Some(_) => bail!("pid {pid} now belongs to another session; nothing killed"),
        None => bail!("pid {pid} is no longer running; nothing killed"),
    }
}

/// SIGTERM, then SIGKILL after `GRACE` if still alive. Returns whether SIGKILL was needed.
fn terminate(runner: &impl Runner, pid: u32) -> anyhow::Result<bool> {
    runner.signal(pid, Signal::Term)?;
    let mut waited = Duration::ZERO;
    while waited < GRACE {
        if !runner.alive(pid) {
            return Ok(false);
        }
        runner.sleep(POLL);
        waited += POLL;
    }
    if !runner.alive(pid) {
        return Ok(false);
    }
    runner.signal(pid, Signal::Kill)?;
    Ok(true)
}

/// Kills the Claude process `pid`; its pane and shell stay.
pub fn kill(
    runner: &impl Runner,
    source: &impl Source,
    pid: u32,
    session_id: &str,
) -> anyhow::Result<Outcome> {
    let session = verify(source, pid, session_id)?;
    let forced = terminate(runner, pid)?;
    Ok(Outcome::Done(format!(
        "killed {}{}",
        session.name,
        if forced { " (SIGKILL)" } else { "" }
    )))
}

/// Kills the Claude process and its pane. `pane_id` is the pane the user saw; it must
/// still be the pane resolved for the pid, and hold nothing else.
pub fn kill_with_pane(
    runner: &impl Runner,
    source: &impl Source,
    pid: u32,
    session_id: &str,
    pane_id: &str,
) -> anyhow::Result<Outcome> {
    let session = verify(source, pid, session_id)?;
    let Some(pane) = session.pane.as_ref().filter(|p| p.pane_id == pane_id) else {
        bail!(
            "{} is no longer in pane {pane_id}; nothing killed",
            session.name
        );
    };
    if !pane.sole {
        bail!("pane {pane_id} runs other processes; nothing killed");
    }
    let forced = terminate(runner, pid)?;
    // A pane whose own process was Claude closes with it.
    if pane_exists(runner, pane_id) {
        runner.tmux(&["kill-pane", "-t", pane_id])?;
    }
    Ok(Outcome::Done(format!(
        "killed {} and pane {}{}",
        session.name,
        pane.target,
        if forced { " (SIGKILL)" } else { "" }
    )))
}

fn pane_exists(runner: &impl Runner, pane_id: &str) -> bool {
    runner
        .tmux(&["list-panes", "-a", "-F", "#{pane_id}"])
        .is_ok_and(|out| out.lines().any(|line| line == pane_id))
}

/// The command that resumes a session from the user's shell: POSIX, or PowerShell on
/// Windows, where tmux does not run.
pub fn resume_outside_tmux(session_id: &str, cwd: &Path) -> String {
    let cwd = cwd.to_string_lossy();
    if cfg!(windows) {
        // Single quotes take everything literally in PowerShell; `'` doubles.
        format!(
            "Set-Location -LiteralPath '{}'; claude --resume '{}'",
            cwd.replace('\'', "''"),
            session_id.replace('\'', "''")
        )
    } else {
        format!(
            "cd {} && claude --resume {}",
            shell_quote(&cwd),
            shell_quote(session_id)
        )
    }
}

/// Single-quotes `text` for a POSIX shell when it needs it.
pub fn shell_quote(text: &str) -> String {
    let plain = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./:@%+=,".contains(c));
    if plain {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}
