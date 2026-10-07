`claustro`: Claude-Code-only TUI for the "I'll come back to this answer later" workflow. Lists the Claude Code sessions running now (mostly in tmux panes), keeps a saved-for-later list with notes, and kills, jumps to or resumes sessions. Rust library (`src/lib.rs`) under a clap CLI and a ratatui TUI.

- Key commands
  - `cargo test`, `cargo clippy --all-targets -- -D warnings`
  - `claustro` (wrapper in `~/.local/bin/`) runs the release build

- Rules
  - Claude Code owns `~/.claude/`; claustro only reads it. Claustro's own state lives under `$XDG_DATA_HOME/claustro/`.
  - Never kill or send keys to a process without an explicit user action.
  - Private, no remote.

- Iron Laws
  - Tokens are expensive, state of the art models need minimal guidance, don't repeat yourself, don't babysit, don't be over-specific.
  - AI-native project. All code is AI-generated.
  - Minimal attention when model implements without errors, we document in more detail when model struggles.
  - Do not expect the user to have read each line, don't lose him on the internals, give visibility on a higher-architectural level.
  - No journaling: code comments / documentation describe current state, they don't carry a log of their own edit history.
