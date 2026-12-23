<div align="center">

<picture><source media="(prefers-color-scheme: dark)" srcset="assets/banner/banner-dark.svg"><img alt="claustro: Dead simple TUI to save Claude sessions" src="assets/banner/banner-light.svg"></picture>

Park a Claude Code or Codex session, close its pane, come back to the answer later.

[![CI][ci-badge]][ci]
[![Rust][rust-badge]][cargo]
[![License][license-badge]][license]

---

[Install](#install) • [Quickstart](#quickstart) • [Keys](#keys) • [CLI](#cli) • [How it works](#how-it-works)

---

<img src="assets/demo/demo.gif" alt="claustro: save a session with a note, park it, read the answer in the Saved tab">

</div>

claustro is a terminal UI for the Claude Code and Codex sessions running on this machine, in tmux, zellij or herdr panes, kitty or other terminal windows.
It lists them with the last answer each one gave, keeps a saved list with your notes, and kills, jumps to or resumes sessions.

- See every running session: busy or idle, directory, pane or window, title, last prompt and last answer.
- Save a session with a note. The entry keeps enough to resume it after its process and pane are gone.
- Park a session with one key: save it, stop the process, close the pane.
- Resume a parked session in a new tab of the multiplexer or kitty you run claustro in, in its original directory.

## Why?

<picture><source media="(prefers-color-scheme: dark)" srcset="assets/spots/why-dark.svg"><img align="right" width="160" alt="A monk facing a wall of idle panes" src="assets/spots/why-light.svg"></picture>

You ask Claude something, the answer is long, and you want to read it tomorrow.
Leaving the pane open piles up dozens of idle sessions.
Closing it means you later need the session id and the directory to `claude --resume`.
claustro remembers both, shows the parked answer without opening the session, and resumes it in one keypress.

## Install

<picture><source media="(prefers-color-scheme: dark)" srcset="assets/spots/install-dark.svg"><img align="right" width="160" alt="A monk arriving at the cloister gate" src="assets/spots/install-light.svg"></picture>

Download the archive for your platform from the [latest release](https://github.com/shbernal/claustro/releases/latest) and put `claustro` on your `PATH`. Linux binaries are static (musl), for x86_64 and aarch64; macOS and Windows have x86_64 and arm64 builds.

Or build it from source:

```bash
cargo install --git https://github.com/shbernal/claustro
```

Use `claude` for Claude Code or `codex` for Codex on Linux, and the CLI of whatever hosts your sessions: `tmux`, `zellij`, `herdr`, `kitty` (with remote control on), or `hyprctl` for other terminal windows on Hyprland.
It runs on Linux, macOS and Windows. Windows has no native tmux, so there claustro lists, saves and kills sessions, and prints the command to resume one.

## Quickstart

<picture><source media="(prefers-color-scheme: dark)" srcset="assets/story/story-dark.svg"><img alt="Save with s, park with K, later resume with Enter" src="assets/story/story-light.svg"></picture>

1. Run `claustro` inside tmux, zellij or herdr. The `Live` tab lists the running sessions, most recently active first.
2. Select a session and press `s`, type a note, press `Enter`.
3. Press `K` and confirm with `y`. The process exits and its pane closes when safe.
4. Later, press `Tab` for the `Saved` tab. The detail panel shows your note and the last answer.
5. Press `Enter` on the parked entry. It reopens in a new tab, in its original directory.

## Keys

| Key | Tab | Action |
| --- | --- | --- |
| `Enter` | Live | Jump to the session's pane or window |
| `Enter` | Saved | Running: jump. Parked: resume in a new window. Gone: nothing to do |
| `s` | Live | Save and write a note; on a saved session, show it in `Saved` |
| `n` | both | Edit the note; `Ctrl-e` opens `$EDITOR` |
| `u` | Saved | Unsave |
| `x` | Live | Kill the selected process, keep the pane |
| `X` | Live | Kill the selected process and close its pane |
| `K` | both | Park: save, then kill and close the pane |
| `/` | both | Filter by name, directory, title or note |
| `j`, `k`, `↑`, `↓` | both | Move the cursor; it wraps at the ends |
| `g`, `G`, `Home`, `End` | both | First, last session |
| `Tab`, `1`, `2` | both | Switch tabs |
| `Space`, `PgDn`, `PgUp`, `Ctrl-d`, `Ctrl-u` | both | Scroll the detail panel |
| `r` | both | Refresh |
| `?` | both | Show these keys |
| `q`, `Ctrl-c` | both | Quit |

Kills ask for confirmation first.
`X` and `K` close the pane only when it runs nothing but the selected process. Otherwise they offer to kill just the process.
A terminal window is never closed.

Codex kill and park require an exclusive interactive writer on Linux with
pidfd support. When one process holds multiple threads, use save or jump.
Park writes the bookmark before signaling and keeps it if termination fails.
After Codex exits, claustro closes a remaining pane only if it can verify
the original shell is still there with no other jobs.

`Enter` jumps in place to a pane of the multiplexer claustro runs in, and to a kitty or terminal window from anywhere.
Outside any multiplexer, it quits and prints the command to run instead: `tmux attach …` or `zellij attach …` for a jump, `cd <dir> && claude --resume <id>` for a resume.
Inside a different multiplexer, it shows the attach command and stays, so one multiplexer does not end up nested in the other.

## CLI

```bash
claustro list
```

The other subcommands are `save <session> [--note TEXT]`, `unsave <session>`, `note <session> [TEXT]` and `saved`.
Qualify a selector with `claude:` or `codex:` to resolve collisions, e.g. `claustro save codex:01a2a3`. Legacy saved entries default to Claude.
A session is a session id or unique prefix, a name or, for `save`, a pid.
`list` and `saved` take `--json`.

## How it works

<picture><source media="(prefers-color-scheme: dark)" srcset="assets/spots/how-it-works-dark.svg"><img align="right" width="160" alt="A monk reading a ledger, quill set aside" src="assets/spots/how-it-works-light.svg"></picture>

On Linux, claustro reads Codex writer locks and rollouts under `$CODEX_HOME` (default `~/.codex`). Live and Saved show interactive threads with their provider, last prompt and last completed answer. Jump, save, note and unsave work across providers. Discovery failures appear independently. Affected saved entries show `unknown` until discovery succeeds.

`claude agents --json` decides which Claude sessions are alive.
claustro joins each one with its per-process file in `~/.claude/sessions/`, the pane or window it runs in and the tail of its transcript.
It reads `~/.claude/` and never writes to it.
The saved list lives in `$XDG_DATA_HOME/claustro/saved.json` (default `~/.local/share`, on macOS too), `%APPDATA%\claustro\saved.json` on Windows, or `CLAUSTRO_DATA_DIR`.

```mermaid
flowchart LR
    agents["claude agents --json"]
    sessions["~/.claude/sessions/&lt;pid&gt;.json"]
    transcript["transcript tail"]
    hosts["tmux, zellij, herdr, kitty, Hyprland"]
    claustro(["claustro"])
    saved[("saved.json")]

    agents --> claustro
    sessions -. read-only .-> claustro
    transcript -. read-only .-> claustro
    hosts --> claustro
    claustro <--> saved
    claustro -- "jump, kill, resume" --> hosts
```

Those Claude Code files are undocumented internals.
[docs/data-sources.md](docs/data-sources.md) describes them and the version they were checked against.

[ci]: https://github.com/shbernal/claustro/actions/workflows/ci.yml
[ci-badge]: https://img.shields.io/github/actions/workflow/status/shbernal/claustro/ci.yml?branch=main&style=for-the-badge&label=CI&logo=githubactions&logoColor=F0CF6A&labelColor=211A14&color=4F7A3A
[cargo]: Cargo.toml
[rust-badge]: https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2Fshbernal%2Fclaustro%2Fmain%2FCargo.toml&query=%24.package.rust-version&prefix=%E2%89%A5&style=for-the-badge&label=rust&logo=rust&logoColor=F0CF6A&labelColor=211A14&color=B83A26
[license]: LICENSE
[license-badge]: https://img.shields.io/github/license/shbernal/claustro?style=for-the-badge&logo=opensourceinitiative&logoColor=F0CF6A&labelColor=211A14&color=2D5687

### Resuming a saved thread

Enter checks the provider again and jumps if the thread is already running.
Otherwise it runs `codex resume <uuid>` or `claude --resume <id>` in the
saved directory, or prints a shell command outside a supported host. Codex
requires the original directory, a readable rollout and no active writer.
For Claude you can confirm using your home directory if the original is gone.
