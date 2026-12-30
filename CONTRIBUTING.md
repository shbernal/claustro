# Contributing to claustro

claustro is an AI-native project. All of the code is AI-generated, and contributions written the same way are welcome.

## Setup

claustro is a Rust crate; `rust-version` in `Cargo.toml` is the minimum toolchain. Running it needs `claude` or, on Linux, `codex` or `grok`, and for panes the CLI of the host: `tmux`, `zellij`, `herdr`, `kitty` or `hyprctl`.

```bash
git clone https://github.com/shbernal/claustro.git
cd claustro
cargo run --release
```

## Commands

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt
cargo test --test tui -- --ignored --nocapture   # print the TUI over the sessions on your machine
```

There are no git hooks. CI runs a format check, then clippy and the tests on Linux, macOS and Windows, on every push to `main` and every pull request.

## Testing by hand

- `CLAUSTRO_DATA_DIR=<dir>` keeps your real saved list out of the way.
- Run claustro on a separate tmux server (`tmux -L test`), zellij or herdr session so jumps and resumes do not switch your own client.
- Side effects (host commands, signals) go through `actions::Runner`; tests use a fake.
- Fixtures in `tests/fixtures/claude/` hold no personal content.

## Claude Code internals

claustro reads undocumented Claude Code files under `~/.claude/` and never writes there. [docs/data-sources.md](docs/data-sources.md) describes each format and the version it was checked against. When a Claude Code update breaks something, start there, and update it with the fix.

## Commits

Commit messages carry no AI attribution: no `Co-authored-by:` trailer for a tool, no "Generated with" line. CI rejects a commit that has one, so turn your harness's commit attribution off. The disclosure goes in the pull request instead.

## Releases

Bump `version` in `Cargo.toml` through a pull request, then push a matching tag (`git tag v0.1.0 && git push origin v0.1.0`). The release workflow checks the tag against `Cargo.toml`, builds the binaries for Linux, macOS and Windows, and publishes a GitHub release with notes generated from the merged pull requests.

## Compatibility

claustro does not preserve backwards compatibility, including the format of its saved list.

## Issues and pull requests

Fully AI-generated issues and pull requests are welcome. Name the harness and the model you used in the issue or pull request body.
