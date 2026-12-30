//! List, save, kill, jump to and resume Claude Code, Codex and Grok sessions.

pub mod actions;
pub mod codex;
mod grok;
pub mod host;
pub mod live;
pub mod saved;
pub mod transcript;
pub mod tui;

use anyhow::{Context, bail};
use jiff::Timestamp;

/// Compact age: `45s`, `12m`, `5h`, `3d`.
pub fn age(then: Timestamp, now: Timestamp) -> String {
    let secs = now.duration_since(then).as_secs().max(0);
    match secs {
        0..60 => format!("{secs}s"),
        60..3600 => format!("{}m", secs / 60),
        3600..86_400 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86_400),
    }
}

/// Opens `$VISUAL` or `$EDITOR` (default `vi`, `notepad` on Windows) on `text` and
/// returns the edited text, without its trailing newline.
pub fn edit_in_editor(text: &str) -> anyhow::Result<String> {
    use std::io::Write;
    let default = if cfg!(windows) { "notepad" } else { "vi" };
    let editor = std::env::var("VISUAL")
        .or_else(|_| std::env::var("EDITOR"))
        .unwrap_or_else(|_| default.to_owned());
    let stamp = Timestamp::now().as_nanosecond();
    let path =
        std::env::temp_dir().join(format!("claustro-note-{}-{stamp}.md", std::process::id()));
    // `create_new` refuses a file planted at the path in a shared temp directory.
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .context("writing the note for the editor")?;
    let status = editor_command(&editor, &path)
        .status()
        .with_context(|| format!("running {editor}"));
    let edited = std::fs::read_to_string(&path);
    let _ = std::fs::remove_file(&path);
    if !status?.success() {
        bail!("{editor} exited with an error; note unchanged");
    }
    Ok(edited?.trim_end_matches(['\r', '\n']).to_owned())
}

/// Through the shell, so an editor with arguments (`code --wait`) works.
fn editor_command(editor: &str, path: &std::path::Path) -> std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut command = std::process::Command::new("cmd");
        command.raw_arg(format!("/S /C \"{editor} \"{}\"\"", path.display()));
        command
    }
    #[cfg(not(windows))]
    {
        let mut command = std::process::Command::new("sh");
        command
            .arg("-c")
            .arg(format!("{editor} \"$1\""))
            .arg("sh")
            .arg(path);
        command
    }
}

pub fn valid_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
