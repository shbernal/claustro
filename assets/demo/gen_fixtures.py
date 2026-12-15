"""Write fictional Claude Code data into a sandbox HOME.

Usage: gen_fixtures.py <home> <pids-file>
<pids-file> holds one "<window> <pane_id> <pid>" line per demo pane, from setup.sh.
Writes <home>/.claude/{projects,sessions}, <home>/agents.json (read by the stub `claude`)
and a parked entry in <home>/.local/share/claustro/saved.json.
"""
import json
import os
import sys
import time
from pathlib import Path

home = Path(sys.argv[1])
panes = {}
for line in Path(sys.argv[2]).read_text().split("\n"):
    if line.strip():
        window, pane_id, pid = line.split()
        panes[window] = (pane_id, int(pid))

now = int(time.time() * 1000)
MIN = 60_000

PARSER_ANSWER = """The tokenizer treats every `"` as a toggle, so a quote inside a quoted string closes it early. Nested quotes need the lexer to remember *which* quote opened the string.

## What happens today

1. `lex_string` sees `"` and sets `in_string = true`.
2. The next `"` it meets, even one escaped as `\\"`, sets it back to `false`.
3. The rest of the line is lexed as bare words, and `parse_value` fails on the stray `"`.

## Fix

Track the opening delimiter and honour escapes:

```rust
fn lex_string(&mut self, open: char) -> Result<Token> {
    let mut out = String::new();
    while let Some(c) = self.next() {
        match c {
            '\\\\' => out.push(self.escape()?),
            c if c == open => return Ok(Token::Str(out)),
            c => out.push(c),
        }
    }
    Err(self.error("unterminated string"))
}
```

## Tests to add

- `"say \\"hi\\""` lexes to one string, `say "hi"`.
- `'it''s'` stays two tokens: single quotes do not double up.
- An unterminated string reports the column where it opened, not end of file.

The fuzz corpus in `fuzz/corpus/lexer` already has two inputs that hit this; they should pass once the change lands. I left the change unstaged so you can review it first."""

WEBHOOK_ANSWER = """For the webhook worker, exponential backoff with full jitter is the safer default.

- Fixed 30 s: simple, but every retry hits a recovering endpoint at once.
- Exponential: spreads retries out, yet clients that failed together retry together.
- Exponential with full jitter: a random delay up to the cap, so retries never line up.

## Recommendation

- Base 2 s, cap 10 min, at most 8 attempts (about 40 min in total).
- Store `attempt` and `next_attempt_at` on the delivery row so retries survive a restart.
- Treat 4xx other than 408 and 429 as permanent: retrying a 400 never helps.
- Honour `Retry-After` on 429 and 503 when it is shorter than the cap.

## Next steps

1. Add the two columns in a migration.
2. Replace the `sleep(30)` loop in `worker.py` with a scheduler query on `next_attempt_at`.
3. Emit a `webhook.dead_lettered` metric when attempts run out.

Want me to write the migration?"""

sessions = [
    # window, name, project dir, status, minutes since activity, title, prompt, answer
    ("webapp", "webapp-3f", "src/webapp", "busy", 0,
     "Rate limiting the login endpoint",
     "Add rate limiting to POST /login, 5 attempts per minute per IP",
     "I'll add a token bucket in `middleware/ratelimit.ts` and wire it to the login route. Running the auth tests now."),
    ("parser", "parser-8c", "src/toml-parser", "idle", 4,
     "Nested quotes break the tokenizer",
     "Why does the tokenizer choke on nested quotes?",
     PARSER_ANSWER),
    ("webhooks", "api-1d", "src/api", "idle", 12,
     "Retry strategy for the webhook worker",
     "Compare retry strategies for the webhook worker",
     WEBHOOK_ANSWER),
    ("blog", "blog-a2", "src/blog", "idle", 26,
     "Intro for the SQLite WAL post",
     "Draft an intro for the post on SQLite WAL mode",
     "Here is a first draft:\n\n> Most apps never change SQLite's journal mode, and most of them should. Write-ahead logging lets readers keep reading while a writer commits, and it takes one pragma to turn on.\n\nI kept it to two sentences so the benchmark can come right after."),
    ("dotfiles", "dotfiles-5e", "dotfiles", "idle", 55,
     "Faster shell startup",
     "My zsh takes 900 ms to start, find what is slow",
     "`nvm` accounts for 610 ms of it. Loading it lazily on the first `node`, `npm` or `nvm` call brings startup to 140 ms. The patch is in `zsh/nvm.zsh`."),
]

claude = home / ".claude"
(claude / "sessions").mkdir(parents=True, exist_ok=True)
agents = []
for i, (window, name, rel, status, ago, title, prompt, answer) in enumerate(sessions):
    sid = ["3f2a9c41", "8c71d0e5", "1d4b6a93", "a2e85f17", "5e09c3b8"][i] + f"-4d1f-4a8e-9b2c-5f0e8d7a6b{i + 1:02d}"
    cwd = home / rel
    cwd.mkdir(parents=True, exist_ok=True)
    pane_id, pid = panes[window]
    started = now - (ago + 40 + 15 * i) * MIN
    active = now - ago * MIN - 20_000
    agents.append({"pid": pid, "cwd": str(cwd), "kind": "interactive", "startedAt": started,
                   "sessionId": sid, "name": name, "status": status})
    (claude / "sessions" / f"{pid}.json").write_text(json.dumps({
        "pid": pid, "sessionId": sid, "cwd": str(cwd), "startedAt": started,
        "version": "2.1.286", "kind": "interactive", "tmux": f"work:@0.{pane_id}",
        "name": name, "status": status, "updatedAt": active, "statusUpdatedAt": active}))
    slug = str(cwd).replace("/", "-")
    proj = claude / "projects" / slug
    proj.mkdir(parents=True, exist_ok=True)
    records = [
        {"type": "user", "message": {"role": "user", "content": prompt}, "isSidechain": False},
        {"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": answer}]}, "isSidechain": False},
        {"type": "last-prompt", "lastPrompt": prompt, "sessionId": sid},
        {"type": "ai-title", "aiTitle": title, "sessionId": sid},
    ]
    (proj / f"{sid}.jsonl").write_text("".join(json.dumps(r) + "\n" for r in records))
    os.utime(proj / f"{sid}.jsonl", (active / 1000, active / 1000))

(home / "agents.json").write_text(json.dumps(agents, indent=1))

# One session parked yesterday: transcript on disk, no process.
parked_sid = "0b5d2e71-6c3a-4f80-a1d9-3e7b4c2f9a10"
parked_cwd = home / "src/webapp"
proj = claude / "projects" / str(parked_cwd).replace("/", "-")
parked_prompt = "Plan the move from REST polling to server-sent events for notifications"
parked_answer = ("Server-sent events fit: notifications only flow one way and the proxy already speaks HTTP/1.1.\n\n"
                 "1. Add `GET /events` streaming `text/event-stream`.\n"
                 "2. Keep polling as the fallback for one release.\n"
                 "3. Send a heartbeat comment every 25 s so the load balancer keeps the connection.")
(proj / f"{parked_sid}.jsonl").write_text("".join(json.dumps(r) + "\n" for r in [
    {"type": "user", "message": {"role": "user", "content": parked_prompt}, "isSidechain": False},
    {"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": parked_answer}]}, "isSidechain": False},
    {"type": "last-prompt", "lastPrompt": parked_prompt, "sessionId": parked_sid},
    {"type": "ai-title", "aiTitle": "SSE for notifications", "sessionId": parked_sid},
]))

def iso(ms):
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(ms / 1000))

data = home / ".local/share/claustro"
data.mkdir(parents=True, exist_ok=True)
(data / "saved.json").write_text(json.dumps({"entries": [{
    "sessionId": parked_sid, "cwd": str(parked_cwd), "name": "webapp-71",
    "title": "SSE for notifications", "note": "decide before the sprint review",
    "savedAt": iso(now - 20 * 60 * MIN), "updatedAt": iso(now - 20 * 60 * MIN)}]}, indent=1))
