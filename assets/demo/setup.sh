#!/usr/bin/env bash
# Builds a sandbox for recording the claustro demo: fake HOME with fictional Claude Code
# data, a stub `claude` on PATH, and a separate tmux server (-L claustro-demo) whose panes
# run a renamed copy of `sleep` standing in for Claude. Nothing touches ~/.claude or the
# user's tmux server. Writes .tmp/demo-sandbox/env.sh, which demo.tape sources.
#   ./setup.sh          build (rebuilds from scratch)
#   ./setup.sh down     kill the demo tmux server and remove the sandbox
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
sandbox=$repo/.tmp/demo-sandbox
home=$sandbox/home
sock=claustro-demo
t() { tmux -L "$sock" -f /dev/null "$@"; }

t kill-server 2>/dev/null || true
rm -rf "$sandbox"
[[ ${1:-} == down ]] && exit 0

mkdir -p "$sandbox/bin" "$sandbox/fake" "$home"

# Placeholder process: `sleep`, renamed so tmux reports pane_current_command=claude.
cp "$(command -v sleep)" "$sandbox/fake/claude"

# Stub `claude agents --json`: the template, minus pids that are no longer alive.
cat >"$sandbox/bin/claude" <<EOF
#!/usr/bin/env bash
[[ "\$*" == "agents --json" ]] || { echo "demo stub: only 'agents --json'" >&2; exit 1; }
alive=\$(for p in \$(jq -r '.[].pid' "$home/agents.json"); do kill -0 "\$p" 2>/dev/null && echo "\$p"; done | jq -s .)
jq --argjson alive "\$alive" '[.[] | select(.pid as \$p | \$alive | index(\$p))]' "$home/agents.json"
EOF
chmod +x "$sandbox/bin/claude"

# One window per session; the pane's own process is the placeholder, so the pane is sole.
windows=(webapp parser webhooks blog dotfiles)
t new-session -d -s work -n "${windows[0]}" -x 200 -y 50 "$sandbox/fake/claude" infinity
for w in "${windows[@]:1}"; do t new-window -d -t work -n "$w" "$sandbox/fake/claude" infinity; done
t list-panes -a -F '#{window_name} #{pane_id} #{pane_pid}' >"$sandbox/panes"

python3 "$here/gen_fixtures.py" "$home" "$sandbox/panes"

socket=$(t display -p '#{socket_path}')
cat >"$sandbox/env.sh" <<EOF
export HOME=$home
export CLAUDE_CONFIG_DIR=$home/.claude
export XDG_DATA_HOME=$home/.local/share
export CLAUSTRO_DATA_DIR=$home/.local/share/claustro
export PATH=$sandbox/bin:$repo/target/release:/usr/bin:/bin
export TMUX=$socket,0,0
export TERM=xterm-256color
unset TMUX_PANE
cd $home
EOF
echo "sandbox ready: $sandbox (tmux -L $sock)"
cat "$sandbox/panes"
