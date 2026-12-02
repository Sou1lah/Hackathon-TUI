#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
MANAGER="$ROOT/target/release/hackmgr"
SESSION="hackmgr"

for command in cargo git tmux; do
    if ! command -v "$command" >/dev/null 2>&1; then
        printf 'Required command not found: %s\n' "$command" >&2
        exit 1
    fi
done

if ! cargo build --release --quiet --manifest-path "$ROOT/Cargo.toml"; then
    printf 'Could not build hackmgr.\n' >&2
    exit 1
fi

if [[ ! -f "$ROOT/teams.json" ]]; then
    "$MANAGER" init
fi

if tmux has-session -t "$SESSION" 2>/dev/null; then
    if [[ -n "${TMUX:-}" ]]; then
        exec tmux switch-client -t "$SESSION"
    fi
    exec tmux attach-session -t "$SESSION"
fi

"$MANAGER" setup

printf -v MANAGER_CMD '%q' "$MANAGER"

tmux new-session -d -s "$SESSION" -n wall
for _ in {2..10}; do
    read -r pane width height < <(
        tmux list-panes -t "$SESSION:wall" -F '#{pane_id} #{pane_width} #{pane_height}' |
            awk 'BEGIN { max = -1 } { area = $2 * $3; if (area > max) { max = area; pane = $1; width = $2; height = $3 } } END { print pane, width, height }'
    )
    if (( width * 2 >= height * 3 )); then
        split=-h
    else
        split=-v
    fi
    if ! tmux split-window "$split" -t "$pane"; then
        tmux kill-session -t "$SESSION"
        printf 'Terminal is too small for the 10-pane wall; enlarge it and retry.\n' >&2
        exit 1
    fi
    tmux select-layout -t "$SESSION:wall" tiled
done

for id in {1..10}; do
    tmux send-keys -t "$SESSION:wall.$((id - 1))" \
        "exec $MANAGER_CMD watch $id" C-m
done

tmux new-window -d -t "$SESSION" -n manager
tmux send-keys -t "$SESSION:manager" \
    "exec $MANAGER_CMD" C-m
tmux select-window -t "$SESSION:wall"

if [[ -n "${TMUX:-}" ]]; then
    exec tmux switch-client -t "$SESSION"
fi
exec tmux attach-session -t "$SESSION"
