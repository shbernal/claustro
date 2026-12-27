//! Restore Codex's keyboard mode on its own Linux pseudo-terminal.
use std::fs::{self, File};
use std::io::Write;
use std::os::unix::fs::MetadataExt;

use rustix::fs::{Mode, OFlags, open};

struct Job {
    parent: u32,
    group: u32,
    tty: u64,
    foreground: i32,
    start: u64,
}

impl Job {
    fn read(pid: u32) -> Option<Self> {
        Self::parse(&fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
    }

    fn parse(stat: &str) -> Option<Self> {
        let mut fields = stat.rsplit_once(')')?.1.split_whitespace();
        Some(Self {
            parent: fields.nth(1)?.parse().ok()?,
            group: fields.next()?.parse().ok()?,
            tty: fields.nth(1)?.parse().ok()?,
            foreground: fields.next()?.parse().ok()?,
            start: fields.nth(13)?.parse().ok()?,
        })
    }

    fn owns_terminal(&self) -> bool {
        self.tty != 0 && self.foreground > 0 && self.group == self.foreground as u32
    }
}

pub(super) fn capture(pid: u32, ticks: u64) -> Option<Box<dyn Fn() -> bool>> {
    let codex = Job::read(pid)?;
    if codex.start != ticks || !codex.owns_terminal() {
        return None;
    }
    let shell = Job::read(codex.parent)?;
    if shell.tty != codex.tty || shell.group == codex.group {
        return None;
    }
    // Pin the slave before signaling. Never follow redirected output or reopen
    // a potentially recycled pts number after the writer exits.
    let path = fs::read_link(format!("/proc/{pid}/fd/1")).ok()?;
    path.strip_prefix("/dev/pts")
        .ok()?
        .to_str()?
        .parse::<u32>()
        .ok()?;
    let flags = OFlags::WRONLY | OFlags::NOCTTY | OFlags::NONBLOCK | OFlags::NOFOLLOW;
    let tty = File::from(open(&path, flags, Mode::empty()).ok()?);
    if tty.metadata().ok()?.rdev() != codex.tty {
        return None;
    }
    Some(Box::new(move || {
        let Some(now) = Job::read(codex.parent) else {
            return false;
        };
        if now.start != shell.start
            || now.tty != shell.tty
            || now.group != shell.group
            || !now.owns_terminal()
        {
            return false;
        }
        // Pop Kitty keyboard flags and disable focus events. Leave the shell's
        // bracketed paste and line discipline alone.
        (&tty).write_all(b"\x1b[<u\x1b[?1004l\x1b[?25h").is_ok()
    }))
}

#[test]
fn foreground_job_from_proc_stat() {
    let job =
        Job::parse("42 (name ) here) S 31 42 31 34818 42 0 0 0 0 0 0 0 0 0 0 0 1 0 12345").unwrap();
    assert_eq!((job.parent, job.tty, job.start), (31, 34818, 12345));
    assert!(job.owns_terminal());
    assert!(
        !Job {
            foreground: 31,
            ..job
        }
        .owns_terminal()
    );
}
