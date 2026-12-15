# Data sources

What claustro reads from Claude Code and tmux, and how it joins them.
Checked against Claude Code 2.1.286 and tmux 3.7c.

None of the Claude Code files are documented interfaces.
When a Claude Code update breaks claustro, start here: compare each format below with what the new version writes.
Fixtures in `tests/fixtures/claude/` are trimmed copies of these formats.

## `claude agents --json`

The authority on which sessions are alive. Code: `src/live.rs`.

A JSON array, one object per running session:

```json
{"pid": 1243027, "cwd": "/home/me/src/webapp", "kind": "interactive", "startedAt": 1790844806375, "sessionId": "1d07257d-…", "name": "webapp-1f", "status": "idle"}
```

- `startedAt` is in milliseconds.
- `kind` seen: `interactive`. `background` is assumed for `claude --bg` sessions.
- `status` seen: `idle`, `busy`.
- An unseen `kind` or `status` loads as `Unknown` and does not fail the load.
- `name` is derived by Claude Code per process. A resumed session gets a new name, which claustro copies into its saved entry when it sees the session running.
- It needs no TTY and takes about 0.2 s with 36 sessions. The TUI runs it on a background thread every 3 s.

A failing command is the only error that stops loading the live list.

## `~/.claude/sessions/<pid>.json`

Per-process file, read only to enrich a session that `claude agents` lists.
Files of dead processes stay in the directory, so a file is never proof of life.
A file whose `sessionId` differs from the listed session is stale (pid reuse) and ignored.

Fields read, all optional:

| Field | Use |
| --- | --- |
| `sessionId` | detect a stale file |
| `tmux` | `<session_name>:<window_id>.<pane_id>`, for example `4:@42.%42`; the pane id is tried first |
| `version` | shown in `list --json` |
| `updatedAt`, `statusUpdatedAt` | milliseconds; feed the "most recently active" sort |

`CLAUDE_CONFIG_DIR` replaces `~/.claude` when set.

## Transcripts: `~/.claude/projects/<slug>/<sessionId>.jsonl`

Found by globbing `projects/*/<sessionId>.jsonl`, without rebuilding the slug. Code: `src/transcript.rs`.

The file is read backwards in 256 KiB chunks until these three are found:

| Record `type` | Field | Shown as |
| --- | --- | --- |
| `ai-title` | `aiTitle` | title (the latest record wins) |
| `last-prompt` | `lastPrompt` | last prompt |
| `assistant` | `message.content[]` blocks of `type: "text"` | last answer, cut at 6000 characters |

Assistant records holding only `thinking` or `tool_use` blocks are skipped, and so are records with `isSidechain: true` (subagents).
A missing or unreadable transcript leaves the fields empty.
The TUI caches summaries by path, size and mtime.

A saved session counts as parked while its transcript exists, and gone once it does not.

## tmux

```
tmux list-panes -a -F '#{session_name}\t#{window_id}\t#{window_index}\t#{window_name}\t#{pane_index}\t#{pane_id}\t#{pane_pid}\t#{pane_current_command}'
```

The separators must be real tab characters; tmux 3.7c prints a literal `\t` as two characters.
No tmux server means no panes, which is a normal state.

### Resolving a session's pane

1. Walk the Claude pid's ancestors through the process table (`sysinfo`: `/proc` on Linux, `libproc` on macOS).
2. The pane named by the session file's `tmux` field wins, but only if its `pane_pid` is the Claude pid or one of those ancestors.
3. Otherwise, the first ancestor that is some pane's `pane_pid`.

A pane is sole, so `X` and `K` may close it, when `pane_pid` is the Claude process itself (a window opened by resume), or when Claude is the only child of the pane's shell.
Usually Claude's parent is the pane's shell and `pane_current_command` is `claude`.

The pane target shown is `<session_name>:<window_index>.<pane_index>`. Actions address panes by their `%id`, which tmux never reuses within a server.

### Commands claustro runs

| Action | Command |
| --- | --- |
| Jump | `tmux switch-client -t <pane_id>` |
| Resume | `tmux new-window -P -F '#{pane_id}' -c <cwd> -n <name> 'claude --resume <sessionId>'`, then `switch-client` to it |
| Close a pane | `tmux kill-pane -t <pane_id>`, skipped if the pane already closed with Claude |
| Check a pane still exists | `tmux list-panes -a -F '#{pane_id}'` (`display -p -t` on a dead pane exits 0) |

`claude --resume <sessionId>` finds the transcript from any directory (checked on 2.1.337), so a parked session whose directory is gone resumes from `$HOME`.

tmux finds the server and client through `$TMUX`, so claustro running inside another tmux server acts on that server.

## Killing

Before any kill, claustro re-runs `claude agents --json` and refuses unless the pid still belongs to the same `sessionId`.
`X` and `K` also refuse unless the freshly resolved pane is the one shown and is still sole.
The kill is `SIGTERM`, then `SIGKILL` after 3 s if the process is still alive (not counting zombies).
Windows has no `SIGTERM`, so there the first signal already terminates the process.
