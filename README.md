<div align="center">

# claustro

Park a Claude Code session, close its pane, come back to the answer later.

---

[Install](#install) • [Quickstart](#quickstart) • [Keys](#keys) • [CLI](#cli) • [How it works](#how-it-works)

---

</div>

<!-- Demo: record the TUI with VHS (Live tab, save with a note, K to park, Saved tab, Enter to resume) into assets/demo.gif. -->

claustro is a terminal UI for the Claude Code sessions running on this machine, most of them in tmux panes.
It lists them with the last answer each one gave, keeps a saved list with your notes, and kills, jumps to or resumes sessions.

- See every running session: busy or idle, directory, tmux pane, title, last prompt and last answer.
- Save a session with a note. The entry keeps enough to resume it after its process and pane are gone.
- Park a session with one key: save it, kill Claude, close the pane.
- Resume a parked session in a new tmux window, in its original directory.

## Why?

You ask Claude something, the answer is long, and you want to read it tomorrow.
Leaving the pane open piles up dozens of idle sessions.
Closing it means you later need the session id and the directory to `claude --resume`.
claustro remembers both, shows the parked answer without opening the session, and resumes it in one keypress.

## Install

```bash
cargo install --git https://github.com/shbernal/claustro
```

It needs `claude` and, for panes, `tmux` on `PATH`.
It runs on Linux, macOS and Windows. Windows has no native tmux, so there claustro lists, saves and kills sessions, and prints the command to resume one.

## Quickstart

1. Run `claustro` inside tmux. The `Live` tab lists the running sessions, most recently active first.
2. Select a session and press `s`, type a note, press `Enter`.
3. Press `K` and confirm with `y`. Claude exits and its pane closes.
4. Later, press `Tab` for the `Saved` tab. The detail panel shows your note and the last answer.
5. Press `Enter` on the parked entry. It reopens in a new tmux window, in its original directory.

## Keys

| Key | Tab | Action |
| --- | --- | --- |
| `Enter` | Live | Jump to the session's tmux pane |
| `Enter` | Saved | Running: jump. Parked: resume in a new window. Gone: nothing to do |
| `s` | Live | Save and write a note; on a saved session, show it in `Saved` |
| `n` | both | Edit the note; `Ctrl-e` opens `$EDITOR` |
| `u` | Saved | Unsave |
| `x` | Live | Kill the Claude process, keep the pane |
| `X` | Live | Kill the Claude process and close its pane |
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
`X` and `K` close the pane only when it runs nothing but that Claude process; otherwise they kill Claude alone and say why.

Outside tmux, `Enter` quits and prints the command to run instead: `tmux attach …` for a jump, `cd <dir> && claude --resume <id>` for a resume.

## CLI

```bash
claustro list
```

The other subcommands are `save <session> [--note TEXT]`, `unsave <session>`, `note <session> [TEXT]` and `saved`.
A session is a session id or unique prefix, a name or, for `save`, a pid.
`list` and `saved` take `--json`.

## How it works

`claude agents --json` decides which sessions are alive.
claustro joins each one with its per-process file in `~/.claude/sessions/`, its tmux pane and the tail of its transcript.
It reads `~/.claude/` and never writes to it.
The saved list lives in `$XDG_DATA_HOME/claustro/saved.json` (default `~/.local/share`, on macOS too), `%APPDATA%\claustro\saved.json` on Windows, or `CLAUSTRO_DATA_DIR`.

Those Claude Code files are undocumented internals.
[docs/data-sources.md](docs/data-sources.md) describes them and the version they were checked against.

## License

[MIT](LICENSE)
