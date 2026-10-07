//! List, save, kill, jump to and resume Claude Code sessions.

pub mod actions;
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

/// Opens `$VISUAL` or `$EDITOR` (default `vi`) on `text` and returns the edited text,
/// without its trailing newline.
pub fn edit_in_editor(text: &str) -> anyhow::Result<String> {
    let editor = std::env::var("VISUAL")
        .or_else(|_| std::env::var("EDITOR"))
        .unwrap_or_else(|_| "vi".to_owned());
    let path = std::env::temp_dir().join(format!("claustro-note-{}.md", std::process::id()));
    std::fs::write(&path, text).context("writing the note for the editor")?;
    // Through the shell, so an editor with arguments (`code --wait`) works.
    let status = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!("{editor} \"$1\""))
        .arg("sh")
        .arg(&path)
        .status()
        .with_context(|| format!("running {editor}"));
    let edited = std::fs::read_to_string(&path);
    let _ = std::fs::remove_file(&path);
    if !status?.success() {
        bail!("{editor} exited with an error; note unchanged");
    }
    Ok(edited?.trim_end_matches('\n').to_owned())
}
