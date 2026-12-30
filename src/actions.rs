//! Acting on sessions: jump to a pane, resume a parked session, kill a Claude process
//! or its pane. Every side effect goes through a `Runner`, so tests use a fake.

#[cfg(target_os = "linux")]
mod terminal;

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, bail};

use crate::host::{self, Backend, Here};
use crate::live::{self, Key, LiveSession, Pane, Provider, Source};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Term,
    Kill,
}

pub trait Runner {
    /// Capture before TERM. The callback succeeds once the shell owns the tty again.
    fn codex_cleanup(&self, _pid: u32, _ticks: u64) -> Option<Box<dyn Fn() -> bool>> {
        None
    }
    fn signal_verified(
        &self,
        pid: u32,
        signal: Signal,
        verify: impl FnOnce() -> anyhow::Result<()>,
    ) -> anyhow::Result<()>;
    fn available(&self, program: &str) -> bool;
    /// Runs `program` and returns its stdout; a failing exit is an error.
    fn run(&self, program: &str, args: &[&str]) -> anyhow::Result<String>;
    fn signal(&self, pid: u32, signal: Signal) -> anyhow::Result<()>;
    /// The process exists and is not a zombie.
    fn alive(&self, pid: u32) -> bool;
    fn sleep(&self, duration: Duration);
    /// Where claustro runs.
    fn here(&self) -> Here;
}

/// This machine.
pub struct System;

impl Runner for System {
    #[cfg(target_os = "linux")]
    fn codex_cleanup(&self, pid: u32, ticks: u64) -> Option<Box<dyn Fn() -> bool>> {
        terminal::capture(pid, ticks)
    }

    fn signal_verified(
        &self,
        pid: u32,
        signal: Signal,
        verify: impl FnOnce() -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        #[cfg(target_os = "linux")]
        {
            use rustix::process::{self, Pid, PidfdFlags};
            let pid = Pid::from_raw(i32::try_from(pid)?).context("invalid pid")?;
            // Pin the process before verification so PID reuse cannot redirect the signal.
            let fd = process::pidfd_open(pid, PidfdFlags::empty())?;
            verify()?;
            process::pidfd_send_signal(
                fd,
                match signal {
                    Signal::Term => process::Signal::TERM,
                    Signal::Kill => process::Signal::KILL,
                },
            )?;
            Ok(())
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (pid, signal, verify);
            bail!("Verified signals require Linux")
        }
    }

    fn available(&self, program: &str) -> bool {
        std::env::var_os("PATH").is_some_and(|paths| {
            std::env::split_paths(&paths).any(|dir| {
                let path = dir.join(program);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    path.metadata()
                        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
                }
                #[cfg(not(unix))]
                {
                    ["exe", "cmd", "bat"]
                        .iter()
                        .any(|ext| path.with_extension(ext).is_file())
                }
            })
        })
    }
    fn run(&self, program: &str, args: &[&str]) -> anyhow::Result<String> {
        let output = Command::new(program)
            .args(args)
            .output()
            .with_context(|| format!("running {program}"))?;
        if !output.status.success() {
            bail!(
                "{program} {}: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn signal(&self, pid: u32, signal: Signal) -> anyhow::Result<()> {
        let system = crate::live::processes(Some(pid), false);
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
        crate::live::processes(Some(pid), false)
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

    fn here(&self) -> Here {
        Here::find(&live::Source::processes(&live::Machine::default()), |key| {
            std::env::var(key).ok()
        })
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

/// Brings the pane to the front: in place when claustro runs in the same multiplexer,
/// through the window manager or kitty from anywhere, else by printing the command that
/// attaches to it.
pub fn jump(runner: &impl Runner, pane: &Pane) -> anyhow::Result<Outcome> {
    let here = runner.here();
    let jumped = Outcome::Done(format!("jumped to {}", pane.target));
    let (session, id) = (pane.session.as_str(), pane.id.as_str());
    match pane.backend {
        Backend::Tmux if here.is(Backend::Tmux) => {
            runner.run("tmux", &["switch-client", "-t", id])?;
        }
        Backend::Tmux => {
            return Ok(attach(
                &here,
                pane,
                format!(
                    "tmux attach -t {} \\; select-window -t {id} \\; select-pane -t {id}",
                    shell_quote(session)
                ),
            ));
        }
        Backend::Zellij if here.is(Backend::Zellij) && here.session == session => {
            // `focus-pane-id` does not leave the current tab by itself.
            if !pane.tab.is_empty() {
                runner.run("zellij", &["action", "go-to-tab-by-id", &pane.tab])?;
            }
            runner.run("zellij", &["action", "focus-pane-id", id])?;
        }
        Backend::Zellij if here.is(Backend::Zellij) => {
            runner.run(
                "zellij",
                &["action", "switch-session", session, "--pane-id", id],
            )?;
        }
        Backend::Zellij => {
            return Ok(attach(
                &here,
                pane,
                format!("zellij attach {}", shell_quote(session)),
            ));
        }
        Backend::Herdr if here.is(Backend::Herdr) && here.session == session => {
            // `agent focus` takes a pane herdr sees as an agent; any other gets its tab.
            if runner
                .run("herdr", &host::herdr_args(session, &["agent", "focus", id]))
                .is_err()
            {
                runner.run(
                    "herdr",
                    &host::herdr_args(session, &["tab", "focus", &pane.tab]),
                )?;
            }
        }
        Backend::Herdr => {
            let command = if session.is_empty() {
                "herdr".to_owned()
            } else {
                format!("herdr session attach {}", shell_quote(session))
            };
            return Ok(attach(&here, pane, command));
        }
        Backend::Kitty => {
            let window = format!("id:{id}");
            runner.run(
                "kitty",
                &["@", "--to", session, "focus-window", "--match", &window],
            )?;
        }
        Backend::Window => {
            let window = format!("address:{id}");
            runner.run("hyprctl", &["dispatch", "focuswindow", &window])?;
        }
    }
    Ok(jumped)
}

/// Outside any multiplexer, leave and print `command`. Inside another one, stay: running
/// it there would nest one multiplexer in the other.
fn attach(here: &Here, pane: &Pane, command: String) -> Outcome {
    match here.backend.filter(|b| b.multiplexer()) {
        None => Outcome::Exit(command),
        Some(backend) => Outcome::Done(format!(
            "{} is in {}, claustro in {}; from another terminal: {command}",
            pane.target,
            pane.backend.label(),
            backend.label()
        )),
    }
}

/// Recheck ownership before opening a second process.
pub fn revisit(
    runner: &impl Runner,
    source: &impl Source,
    key: &Key,
    name: &str,
    cwd: &Path,
) -> anyhow::Result<Outcome> {
    let rows = live::load_provider(source, key.provider)?;
    let mut matching = rows.iter().filter(|s| s.key == *key);
    if let Some(row) = matching.next() {
        if matching.next().is_some() {
            bail!("Multiple live instances, choose one in Live")
        }
        return jump(
            runner,
            row.pane
                .as_ref()
                .context("Already running without a known pane")?,
        );
    }
    source.check_resume(key)?;
    if !cwd.is_dir() {
        bail!("Working directory unavailable: {}", cwd.display())
    }
    resume(runner, key, name, cwd)
}

/// Opens the provider's resume command in `cwd` in a new tab of claustro's multiplexer or kitty,
/// named `name`, and goes there. Elsewhere, leaves and prints the command.
pub fn resume(runner: &impl Runner, key: &Key, name: &str, cwd: &Path) -> anyhow::Result<Outcome> {
    let here = runner.here();
    let session_id = key.session_id.as_str();
    let (program, verb) = match key.provider {
        Provider::Claude => ("claude", "--resume"),
        Provider::Grok if crate::valid_id(session_id) => ("grok", "--resume"),
        Provider::Grok => bail!("Invalid Grok session ID"),
        Provider::Codex if crate::valid_id(session_id) => ("codex", "resume"),
        Provider::Codex => bail!("Invalid Codex thread ID"),
    };
    if !runner.available(program) {
        bail!("{program} executable unavailable on PATH")
    }
    let command = format!("{program} {verb} {}", shell_quote(session_id));
    let cwd_text = cwd.to_string_lossy();
    let cwd_text = cwd_text.as_ref();
    let opened = Outcome::Done(format!("resumed {name} in a new tab"));
    match here.backend {
        Some(Backend::Tmux) => {
            let pane_id = runner.run(
                "tmux",
                &[
                    "new-window",
                    "-P",
                    "-F",
                    "#{pane_id}",
                    "-c",
                    cwd_text,
                    "-n",
                    name,
                    &command,
                ],
            )?;
            let pane_id = pane_id.trim();
            // The window exists either way; a failed switch only means staying here.
            Ok(Outcome::Done(
                match runner.run("tmux", &["switch-client", "-t", pane_id]) {
                    Ok(_) => format!("resumed {name} in a new window"),
                    Err(error) => format!(
                        "resumed {name} in window {pane_id}, but could not switch: {error:#}"
                    ),
                },
            ))
        }
        Some(Backend::Zellij) => {
            runner.run(
                "zellij",
                &[
                    "action", "new-tab", "-n", name, "-c", cwd_text, "--", program, verb,
                    session_id,
                ],
            )?;
            Ok(opened)
        }
        Some(Backend::Herdr) => {
            let session = here.session.as_str();
            let mut create = vec!["tab", "create", "--cwd", cwd_text, "--label", name];
            if !here.workspace.is_empty() {
                create.extend(["--workspace", &here.workspace]);
            }
            let created = runner.run("herdr", &host::herdr_args(session, &create))?;
            let created: serde_json::Value =
                serde_json::from_str(&created).context("reading `herdr tab create`")?;
            let result = &created["result"];
            let (Some(pane_id), Some(tab_id)) = (
                result["root_pane"]["pane_id"].as_str(),
                result["tab"]["tab_id"].as_str(),
            ) else {
                bail!("`herdr tab create` returned no pane");
            };
            runner.run(
                "herdr",
                &host::herdr_args(session, &["pane", "run", pane_id, &command]),
            )?;
            runner.run(
                "herdr",
                &host::herdr_args(session, &["tab", "focus", tab_id]),
            )?;
            Ok(opened)
        }
        Some(Backend::Kitty) => {
            runner.run(
                "kitty",
                &[
                    "@",
                    "--to",
                    &here.session,
                    "launch",
                    "--type=tab",
                    "--cwd",
                    cwd_text,
                    "--tab-title",
                    name,
                    program,
                    verb,
                    session_id,
                ],
            )?;
            Ok(opened)
        }
        Some(Backend::Window) | None => Ok(Outcome::Exit(resume_command(
            program, verb, session_id, cwd,
        ))),
    }
}

/// The running session for `pid`, re-read now; refuses when the pid no longer belongs to
/// `session_id` (it exited, and the pid may have been reused).
pub fn verify(source: &impl Source, pid: u32, session_id: &str) -> anyhow::Result<LiveSession> {
    let sessions = live::load(source)?;
    match sessions.into_iter().find(|s| s.pid == pid) {
        Some(session) if session.key.session_id == session_id => Ok(session),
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

/// Kills the Claude process and its pane. `shown` is the pane the user saw; it must
/// still be the pane resolved for the pid, and hold nothing else.
pub fn kill_with_pane(
    runner: &impl Runner,
    source: &impl Source,
    pid: u32,
    session_id: &str,
    shown: &Pane,
) -> anyhow::Result<Outcome> {
    let session = verify(source, pid, session_id)?;
    let Some(pane) = session.pane.as_ref().filter(|p| p.same(shown)) else {
        bail!(
            "{} is no longer in pane {}; nothing killed",
            session.name,
            shown.target
        );
    };
    if !pane.closable() {
        bail!("pane {} runs other processes; nothing killed", pane.target);
    }
    let forced = terminate(runner, pid)?;
    // A pane whose own process was Claude closes with it.
    if pane_exists(runner, pane) {
        close_pane(runner, pane)?;
    }
    Ok(Outcome::Done(format!(
        "killed {} and pane {}{}",
        session.name,
        pane.target,
        if forced { " (SIGKILL)" } else { "" }
    )))
}

fn pane_exists(runner: &impl Runner, pane: &Pane) -> bool {
    let (session, id) = (pane.session.as_str(), pane.id.as_str());
    match pane.backend {
        // `display -p -t` on a dead pane exits 0.
        Backend::Tmux => runner
            .run("tmux", &["list-panes", "-a", "-F", "#{pane_id}"])
            .is_ok_and(|out| out.lines().any(|line| line == id)),
        Backend::Zellij => runner
            .run("zellij", &["-s", session, "action", "list-panes", "-j"])
            .is_ok_and(|out| {
                host::parse_zellij_panes(&out)
                    .iter()
                    .any(|p| format!("terminal_{}", p.id) == id)
            }),
        Backend::Herdr => runner
            .run("herdr", &host::herdr_args(session, &["pane", "get", id]))
            .is_ok(),
        Backend::Kitty => runner
            .run("kitty", &["@", "--to", session, "ls"])
            .is_ok_and(|out| {
                host::parse_kitty_windows(&out)
                    .iter()
                    .any(|w| w.id.to_string() == id)
            }),
        Backend::Window => false,
    }
}

fn close_pane(runner: &impl Runner, pane: &Pane) -> anyhow::Result<()> {
    let (session, id) = (pane.session.as_str(), pane.id.as_str());
    match pane.backend {
        Backend::Tmux => runner.run("tmux", &["kill-pane", "-t", id]),
        Backend::Zellij => runner.run("zellij", &["-s", session, "action", "close-pane", "-p", id]),
        Backend::Herdr => runner.run("herdr", &host::herdr_args(session, &["pane", "close", id])),
        Backend::Kitty => {
            let window = format!("id:{id}");
            runner.run(
                "kitty",
                &["@", "--to", session, "close-window", "--match", &window],
            )
        }
        Backend::Window => bail!("a terminal window is never closed"),
    }
    .map(drop)
}

/// The command that resumes a session from the user's shell: POSIX, or PowerShell on
/// Windows.
fn resume_command(program: &str, verb: &str, session_id: &str, cwd: &Path) -> String {
    let cwd = cwd.to_string_lossy();
    if cfg!(windows) {
        // Single quotes take everything literally in PowerShell; `'` doubles.
        format!(
            "Set-Location -LiteralPath '{}'; {program} {verb} '{}'",
            cwd.replace('\'', "''"),
            session_id.replace('\'', "''")
        )
    } else {
        format!(
            "cd {} && {program} {verb} {}",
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

/// The process, thread and optional pane must still be the ones confirmed.
pub fn stop_writer(
    runner: &impl Runner,
    source: &impl Source,
    key: &Key,
    pid: u32,
    start_ticks: u64,
    shown: Option<&Pane>,
) -> anyhow::Result<Outcome> {
    if key.provider == Provider::Claude
        || !crate::valid_id(&key.session_id)
        || pid <= 1
        || start_ticks == 0
    {
        bail!("Invalid process target")
    }
    let verify = || {
        let rows = live::load_provider(source, key.provider)?;
        let mut matches = rows.iter().filter(|s| s.pid == pid || s.key == *key);
        let row = matches.next().context("Session exited or switched")?;
        if matches.next().is_some()
            || row.key != *key
            || row.pid != pid
            || row.kind != live::Kind::Interactive
            || row.writer
                != Some(live::Writer {
                    start_ticks,
                    exclusive: true,
                })
        {
            bail!("Session writer changed or is shared")
        }
        if let Some(shown) = shown
            && (!shown.closable()
                || !row.pane.as_ref().is_some_and(|p| {
                    p.same(shown) && p.shell_pid == shown.shell_pid && p.closable()
                }))
        {
            bail!("Session pane changed or is shared")
        }
        source.verify_writer(key, pid, start_ticks)
    };
    let cleanup = if key.provider == Provider::Codex {
        runner.codex_cleanup(pid, start_ticks)
    } else {
        None
    };
    runner.signal_verified(pid, Signal::Term, verify)?;
    let wait = || {
        let mut waited = Duration::ZERO;
        while waited < GRACE && runner.alive(pid) {
            runner.sleep(POLL);
            waited += POLL
        }
        !runner.alive(pid)
    };
    if !wait() {
        if let Err(e) = runner.signal_verified(pid, Signal::Kill, verify) {
            if runner.alive(pid) {
                bail!("Sent SIGTERM, could not escalate: {e:#}. Pane left open")
            }
        } else if !wait() {
            bail!("Sent SIGKILL, exit unconfirmed. Pane left open")
        }
    }
    if let Some(restore) = cleanup {
        retry(runner, || Some(restore()));
    }
    if let Some(pane) = shown {
        if pane.shell_pid == pid || !retry(runner, || live::empty_pane(source, key, pane)) {
            return Ok(Outcome::Done(
                "Process exited. Skipped pane close because an empty pane could not be verified"
                    .into(),
            ));
        }
        close_pane(runner, pane).context("Process exited but pane close failed")?;
        return Ok(Outcome::Done(format!(
            "Closed process and pane {}",
            pane.target
        )));
    }
    Ok(Outcome::Done("Process exited".into()))
}

// Shell prompt helpers can briefly outlive the foreground job.
fn retry(runner: &impl Runner, ready: impl Fn() -> Option<bool>) -> bool {
    for attempt in 0..=5 {
        if attempt > 0 {
            runner.sleep(POLL);
        }
        match ready() {
            Some(false) => continue,
            result => return result.unwrap_or(false),
        }
    }
    false
}
