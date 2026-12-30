# Data sources

What claustro reads from Claude Code, Codex, Grok and their terminal hosts, and how it joins them.
Checked against Claude Code 2.1.286; each host below names the version it was checked against.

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

## Hosts

The program a Claude process runs under. Code: `src/host.rs`, located in `src/live.rs`, driven in `src/actions.rs`.

Walk the session process’s ancestors through the process table (`sysinfo`: `/proc` on Linux, `libproc` on macOS); the nearest ancestor whose process name claustro knows is the host.
Names compare without case or `.exe`: `tmux: server`, `zellij`, `herdr`, `kitty`, terminal emulators (`alacritty`, `foot`, `ghostty`, …), editors (`code`, `zed`, `nvim`, …), `sshd`.
The host's child on that walk is the pane's or window's own process.
A session with no known host shows `-`; an editor or ssh host is shown but cannot be jumped to.

The nearest host wins because environment variables leak: a tmux server started from a zellij pane passes `ZELLIJ_*` on to every tmux pane.

A pane qualifies for closure with `X` or `K` when the selected process is the pane’s root process or its only direct child.

Where claustro itself runs is found the same way, from its own pid and environment.
It decides how `Enter` acts:

- Jump to a multiplexer pane: in place when claustro runs in the same multiplexer.
  Outside any multiplexer, claustro quits and prints the attach command.
  Inside another one, it shows that command and stays, so one multiplexer does not nest in the other.
- Jump to a kitty or terminal window: from anywhere.
- Resume: in a new tab of claustro's own multiplexer or kitty; elsewhere, quit and print the resume command. The examples below use Claude Code. For Codex, substitute `codex resume <uuid>` and keep the original directory.

`claude --resume <sessionId>` finds the transcript from any directory (checked on 2.1.337), so a parked session whose directory is gone can resume from `$HOME` after confirmation.

### tmux

Checked against tmux 3.7c.

```
tmux list-panes -a -F '#{session_name}\t#{window_id}\t#{window_index}\t#{window_name}\t#{pane_index}\t#{pane_id}\t#{pane_pid}\t#{pane_current_command}'
```

The separators must be real tab characters; tmux 3.7c prints a literal `\t` as two characters.
No tmux server means no panes, which is a normal state.

The pane named by the session file's `tmux` field wins, but only if its `pane_pid` is the Claude pid or one of its ancestors; otherwise, the first ancestor that is some pane's `pane_pid`.
The target shown is `<session_name>:<window_index>.<pane_index>`. Actions address panes by their `%id`, which tmux never reuses within a server.
tmux finds the server and client through `$TMUX`, so claustro running inside another tmux server acts on that server.

| Action | Command |
| --- | --- |
| Jump | `tmux switch-client -t <pane_id>` |
| Attach from outside | `tmux attach -t <session> \; select-window -t <pane_id> \; select-pane -t <pane_id>` |
| Resume | `tmux new-window -P -F '#{pane_id}' -c <cwd> -n <name> 'claude --resume <sessionId>'`, then `switch-client` to it |
| Close a pane | `tmux kill-pane -t <pane_id>` |
| Check a pane still exists | `tmux list-panes -a -F '#{pane_id}'` (`display -p -t` on a dead pane exits 0) |

### zellij

Checked against zellij 0.46.1.
Its pane listing has no pids, so the pane comes from Claude's environment: `ZELLIJ_SESSION_NAME` and `ZELLIJ_PANE_ID` (a number).
`zellij -s <session> action list-panes -t -j` confirms the pane exists and gives `tab_id`, `tab_position` and `tab_name`; entries with `is_plugin: true` are skipped.
The target shown is `<session>:<tab_position + 1>.<id>`; actions address the pane as `terminal_<id>`.

| Action | Command |
| --- | --- |
| Jump, same session | `zellij action go-to-tab-by-id <tab_id>`, then `focus-pane-id terminal_<id>` (`focus-pane-id` alone stays in the current tab) |
| Jump, other session | `zellij action switch-session <session> --pane-id terminal_<id>` |
| Attach from outside | `zellij attach <session>` |
| Resume | `zellij action new-tab -n <name> -c <cwd> -- claude --resume <sessionId>` |
| Close a pane | `zellij -s <session> action close-pane -p terminal_<id>` |

A session without an attached client does not create tabs.

### herdr

Checked against herdr 0.9.5. Every command takes `--session <name>` except for the default session.
Claude's environment gives `HERDR_SESSION` and `HERDR_PANE_ID` (`w1:p2`).
`herdr agent list` is tried first: with herdr's Claude integration installed, each Claude pane carries `agent_session.value`, the Claude session id, which survives moving the pane to another workspace (the move changes the pane id).
Otherwise the environment's pane id is looked up in `herdr pane list`.
`herdr workspace list` gives the workspace label shown as the title.

| Action | Command |
| --- | --- |
| Jump, same session | `herdr agent focus <pane_id>`; for a pane herdr does not see as an agent, `herdr tab focus <tab_id>` |
| Attach from outside | `herdr session attach <session>`, or `herdr` for the default session |
| Resume | `herdr tab create --cwd <cwd> --label <name> --workspace <claustro's workspace>`, then `herdr pane run <root_pane.pane_id> 'claude --resume <sessionId>'` and `herdr tab focus <tab.tab_id>` |
| Close a pane | `herdr pane close <pane_id>` |
| Check a pane still exists | `herdr pane get <pane_id>` |

herdr's TUI takes keys in a navigation mode of its own; test by its CLI, not by sending keys to its client.

### kitty

Driven through its remote control socket: Claude's environment gives `KITTY_LISTEN_ON` (set when `listen_on` is configured) and `KITTY_WINDOW_ID`; kitty needs `allow_remote_control` for commands from outside its windows.
`kitty @ --to <socket> ls` confirms the window, whose `pid` must be the host's child, and gives its tab title.
The target shown is `kitty:<window id>`.
Without a socket, a kitty window falls back to the window manager, like any terminal.

| Action | Command |
| --- | --- |
| Jump | `kitty @ --to <socket> focus-window --match id:<id>` |
| Resume | `kitty @ --to <socket> launch --type=tab --cwd <cwd> --tab-title <name> claude --resume <sessionId>` |
| Close a window | `kitty @ --to <socket> close-window --match id:<id>` |

### Terminal windows (Hyprland)

`hyprctl clients -j` lists windows with the `pid` of their process.
A terminal whose process owns exactly one window gets that window; one process serving several windows (kitty, ghostty) cannot be told apart by pid, and gets none.
Jump is `hyprctl dispatch focuswindow address:<address>`. A window is never closed: that would close the terminal.

## Stopping Claude Code

Before stopping Claude Code, claustro re-runs `claude agents --json` and refuses unless the pid still belongs to the same `sessionId`.
`X` and `K` also refuse unless the freshly resolved pane is the one shown and is still sole, and skip closing a pane that already closed with Claude.
The kill is `SIGTERM`, then `SIGKILL` after 3 s if the process is still alive (not counting zombies).
Windows has no `SIGTERM`, so there the first signal already terminates the process.

## Codex on Linux

With codex-cli 0.178.0, an exclusive FLOCK in `/proc/locks` identifies a
candidate writer of `$CODEX_HOME/thread-writer-locks/<uuid>.lock` (default
~/.codex). Inodes alone can collide. Match device and inode through
`/proc/<pid>/fd`, verify the writer in fdinfo, the codex executable, interactive
arguments and stable process start ticks. On Btrfs the device in `/proc/locks`
can differ from stat. Missing discovery inputs mean unavailable.

Match `sessions/YYYY/MM/DD/rollout-*<uuid>.jsonl` by `session_meta.id`, CLI
source, codex-tui originator and user thread source when present. Resume
retains the original header, so check the current invocation too. A process
can retain several writers after switching threads. Each confirmed thread
is live, but a process target needs a fresh unique writer and the same PID
and start ticks. Neither cwd nor timestamps establish ownership.

Codex 0.178.0 writes `response_item` messages with `input_text` blocks marked
user.text in `internal_chat_message_metadata_passthrough.content_item_kinds`.
Other kinds include injected instructions and environment context. Only
assistant `final_answer` `output_text` contributes to the 6,000-character
preview. Read backwards across `task_started` (busy), `task_complete` (idle)
and `turn_aborted` (unknown) events so an unfinished turn keeps the previous
answer. session_meta supplies cwd. Codex 0.180.0 appends names to
`$CODEX_HOME/session_index.jsonl`. The last valid nonempty `thread_name` for
each `id` supplies the name and title. Names refresh independently of rollout
changes. Unnamed sessions use `thread-<first eight ID characters>`.
The reader indexes rollout paths on demand and caches summaries by file size
and modification time.

Codex process actions require a controlling terminal. Before TERM and again
before KILL, open a Linux pidfd, recheck the selected UUID, PID, start ticks
and unique writer, then signal through that descriptor. A changed or
unreadable writer stops escalation. X and K also check the pane and sole
process before signaling. Codex 0.180.0 can leave Kitty keyboard
reporting enabled on TERM. Claustro pins the foreground writer's PTY before
signaling and pops the keyboard flags after exit once the original parent
regains the foreground. This writes terminal controls to the output side only.
X and K close only a matching pane whose original shell has no children.
A busy shell gets five retries at 100 ms intervals for prompt helpers to exit.
A changed or unverified pane stops the retries. Host queries and pane close are
separate operations, so changes after the last query can still race a close.

## Grok Build on Linux

Checked against Grok Build 1.0.116. `src/grok.rs` reads `$GROK_HOME` (default `~/.grok`) without launching Grok.

- `active_sessions.json` lists `session_id`, `pid`, `pid_start`, `cwd` and `opened_at`. Match the start ticks against field 22 of `/proc/<pid>/stat`, check the controlling terminal and executable, and exclude headless commands.
- Under `sessions/<encoded cwd>/<uuid>/`, match `summary.json` by `info.id` and check `info.cwd` for live entries. Read `chat_history.jsonl` backwards for the last user query and assistant text without tool calls. Skip synthetic context.
- The latest `turn_started` or `turn_ended` in `events.jsonl` gives busy or idle status. Kill and park require a unique PID and UUID in the registry and a writable descriptor for that session's event log. Recheck before each signal through a pidfd.
- Resume with `grok --resume <uuid>` from the saved directory. Headless owners also block resume.
