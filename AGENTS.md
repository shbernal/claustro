`claustro`: Claude-Code-only TUI for the "I'll come back to this answer later" workflow. Lists the Claude Code sessions running now (mostly in tmux panes), keeps a saved-for-later list with notes, and kills, jumps to or resumes sessions. Rust library (`src/lib.rs`) under a clap CLI and a ratatui TUI.

- Key commands
  - `claustro` (or `cargo run --release --`) opens the TUI; subcommands `list`, `save`, `unsave`, `note`, `saved`
  - `cargo test`, `cargo clippy --all-targets -- -D warnings`
  - `cargo test --test tui -- --ignored --nocapture` prints the TUI over this machine
  - `CLAUSTRO_DATA_DIR=<dir>` points the saved list elsewhere, for manual tests

- Key documentation
  - [README.md](README.md) usage and keys
  - [CONTRIBUTING.md](CONTRIBUTING.md) setup, checks, commit and PR rules
  - [docs/data-sources.md](docs/data-sources.md) the Claude Code files and tmux formats read, and how they join; check it first when a Claude Code update breaks something

- Rules
  - Claude Code owns `~/.claude/`; claustro only reads it. Claustro's own state lives under `$XDG_DATA_HOME/claustro/`.
  - Never kill or send keys to a process without an explicit user action. Kills re-verify the pid against a fresh `claude agents --json`.
  - Side effects (tmux, signals) go through `actions::Runner`; tests use a fake. Test manually on a separate tmux server (`tmux -L <name>`) so the user's client is not switched.
  - Test fixtures in `tests/fixtures/claude/` hold no personal content.
  - Public at `shbernal/claustro`. `main` is protected: changes land through a pull request with green CI. No git hooks.

- Iron Laws
  - Tokens are expensive, state of the art models need minimal guidance, don't repeat yourself, don't babysit, don't be over-specific.
  - AI-native project. All code is AI-generated.
  - Minimal attention when model implements without errors, we document in more detail when model struggles.
  - Do not expect the user to have read each line, don't lose him on the internals, give visibility on a higher-architectural level.
  - No journaling: code comments / documentation describe current state, they don't carry a log of their own edit history.
