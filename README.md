<div align="center">

<picture><source media="(prefers-color-scheme: dark)" srcset="assets/banner/banner-dark.svg"><img alt="claustro: Dead simple TUI to save Claude sessions" src="assets/banner/banner-light.svg"></picture>

Park a Claude Code, Codex or Grok session, close its pane, come back to the answer later.

[![CI][ci-badge]][ci]
[![Rust][rust-badge]][cargo]
[![License][license-badge]][license]

---

[Install](#install) • [Quickstart](#quickstart) • [Keys](#keys) • [CLI](#cli) • [How it works](#how-it-works)

---

<img src="assets/demo/demo.gif" alt="claustro: save a session with a note, park it, read the answer in the Saved tab">

</div>

claustro is a terminal UI for the Claude Code, Codex and Grok sessions running on this machine, in tmux, zellij or herdr panes, kitty or other terminal windows.
It lists them with the last answer each one gave, keeps a saved list with your notes, and kills, jumps to or resumes sessions.

- See every running session: busy or idle, directory, pane or window, title, last prompt and last answer.
- Save a session with a note. The entry keeps enough to resume it after its process and pane are gone.
- Park a session with one key: save it, stop the process, close the pane.
- Resume a parked session in a new tab of the multiplexer or kitty you run claustro in, in its original directory.

## Why?

<picture><source media="(prefers-color-scheme: dark)" srcset="assets/spots/why-dark.svg"><img align="right" width="160" alt="A monk facing a wall of idle panes" src="assets/spots/why-light.svg"></picture>

You ask Claude Code, Codex or Grok something, the answer is long, and you want to read it tomorrow.
Leaving the pane open piles up dozens of idle sessions.
To resume after closing a pane, you need the session ID and working directory.
claustro remembers both, shows the parked answer without opening the session, and resumes it in one keypress.

## Install

<picture><source media="(prefers-color-scheme: dark)" srcset="assets/spots/install-dark.svg"><img align="right" width="160" alt="A monk arriving at the cloister gate" src="assets/spots/install-light.svg"></picture>

Download the archive for your platform from the [latest release](https://github.com/shbernal/claustro/releases/latest) and put `claustro` on your `PATH`. Linux binaries are static (musl), for x86_64 and aarch64; macOS and Windows have x86_64 and arm64 builds.

With [mise](https://mise.jdx.dev/), install the latest release globally.

```bash
mise use -g github:shbernal/claustro@latest
```

To build from source, run

```bash
cargo install --locked --git https://github.com/shbernal/claustro
```

Claude Code sessions are supported on Linux, macOS and Windows. Codex and Grok Build session discovery requires Linux.
Put `claude`, `codex` or `grok` on your `PATH` along with the CLI for your host.
For kitty, enable remote control. On Hyprland, claustro uses `hyprctl` to focus other terminal windows.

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
`X` and `K` close the pane only when it runs nothing but the selected process. Check the confirmation prompt to see whether the pane will stay open.
A terminal window is never closed.

Codex kill and park require an exclusive interactive writer on Linux with
pidfd support. When one process holds multiple threads, use save or jump.
Grok kill and park require pidfd support, a unique registry entry and a matching process with the session event log open for writing.
Park writes the bookmark before signaling and keeps it if termination fails.
After Codex exits, claustro restores keyboard input when the original shell regains control of the terminal.
For `X` and `K`, it briefly retries while shell prompt helpers finish. It leaves the pane open if it cannot verify that the original shell has no other jobs.

### Jumping and resuming

For a running session, `Enter` focuses its pane in the same multiplexer or its terminal window.
If you need to attach to another multiplexer, claustro shows the attach command.
It exits to the shell when run outside a supported host.

For a parked session, claustro runs `grok --resume <uuid>`, `codex resume <uuid>` or `claude --resume <id>` in the
saved directory, or prints a shell command outside a supported host. Codex
requires the original directory, a readable rollout and no active writer.
Grok requires the original directory, a readable chat history and no active session.
For Claude you can confirm using your home directory if the original is gone.

## CLI

```bash
claustro list
```

The other subcommands are `save <session> [--note TEXT]`, `unsave <session>`, `note <session> [TEXT]` and `saved`.
Qualify a selector with `claude:`, `codex:` or `grok:` to resolve collisions, e.g. `claustro save codex:01a2a3`. Legacy saved entries default to Claude.
A session is a session id or unique prefix, a name or, for `save`, a pid.
`list` and `saved` take `--json`.

## How it works

<picture><source media="(prefers-color-scheme: dark)" srcset="assets/spots/how-it-works-dark.svg"><img align="right" width="160" alt="A monk reading a ledger, quill set aside" src="assets/spots/how-it-works-light.svg"></picture>

On Linux, claustro reads Codex writer locks and rollouts under `$CODEX_HOME` (default `~/.codex`). It reads the Grok Build registry and session logs under `$GROK_HOME` (default `~/.grok`). Live and Saved show interactive threads with their provider, last prompt and last completed answer. Jump, save, note and unsave work across providers. Discovery failures appear independently. Affected saved entries show `unknown` until discovery succeeds.

`claude agents --json` decides which Claude sessions are alive.
claustro joins each one with its per-process file in `~/.claude/sessions/`, the pane or window it runs in and the tail of its transcript.
It reads `~/.claude/` and never writes to it.
The saved list lives in `$XDG_DATA_HOME/claustro/saved.json` (default `~/.local/share`, on macOS too), `%APPDATA%\claustro\saved.json` on Windows, or `CLAUSTRO_DATA_DIR`.

```mermaid
flowchart LR
    agents["claude agents --json"]
    sessions["~/.claude/sessions/&lt;pid&gt;.json"]
    transcript["transcript tail"]
    codex["Codex writer locks and rollouts (Linux)"]
    grok["Grok registry and session logs (Linux)"]
    hosts["tmux, zellij, herdr, kitty, Hyprland"]
    claustro(["claustro"])
    saved[("saved.json")]

    grok -. read-only .-> claustro
    codex -. read-only .-> claustro
    agents --> claustro
    sessions -. read-only .-> claustro
    transcript -. read-only .-> claustro
    hosts --> claustro
    claustro <--> saved
    claustro -- "jump, kill, resume" --> hosts
```

See [Data sources](docs/data-sources.md) for provider file formats, host commands and the checks before closing a pane.

[ci]: https://github.com/shbernal/claustro/actions/workflows/ci.yml
[ci-badge]: https://img.shields.io/github/actions/workflow/status/shbernal/claustro/ci.yml?branch=main&style=for-the-badge&label=CI&logo=githubactions&logoColor=F0CF6A&labelColor=211A14&color=4F7A3A
[cargo]: Cargo.toml
[rust-badge]: https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2Fshbernal%2Fclaustro%2Fmain%2FCargo.toml&query=%24.package.rust-version&prefix=%E2%89%A5&style=for-the-badge&label=rust&logo=rust&logoColor=F0CF6A&labelColor=211A14&color=B83A26
[license]: LICENSE
[license-badge]: https://img.shields.io/github/license/shbernal/claustro?style=for-the-badge&logo=opensourceinitiative&logoColor=F0CF6A&labelColor=211A14&color=2D5687
