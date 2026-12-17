#!/usr/bin/env bash
# Smoke-check a railui GUI binary on the current desktop session.
#
# Usage: scripts/smoke_ui.sh <binary> [args...]
# Env:
#   SMOKE_HOLD=<seconds>   How long the process must stay alive (default 2)
#   SMOKE_SHOT=<file.png>  Optional grim screenshot after the hold
#
# A pass means: the binary started, printed "railui: window opened", stayed
# alive for the hold period, and was stopped by this script. It does not prove
# layout, interactions, or frame rate.

set -u

if [[ $# -lt 1 ]]; then
    echo "usage: scripts/smoke_ui.sh <binary> [args...]" >&2
    exit 2
fi

BIN=$1
shift

if [[ ! -x "$BIN" ]]; then
    echo "smoke: not executable: $BIN" >&2
    exit 2
fi

HOLD=${SMOKE_HOLD:-2}
LOG=$(mktemp "${TMPDIR:-/tmp}/railui-smoke-XXXXXX.log")
cleanup() {
    rm -f "$LOG"
}
trap cleanup EXIT

RAILUI_SMOKE=1 RAILUI_NO_WATCH=1 RAILUI_TRACE=1 "$BIN" "$@" >"$LOG" 2>&1 &
PID=$!

opened=0
for _ in $(seq 1 100); do
    if grep -q "window opened" "$LOG"; then
        opened=1
        break
    fi
    if ! kill -0 "$PID" 2>/dev/null; then
        break
    fi
    sleep 0.1
done

if [[ "$opened" -ne 1 ]]; then
    echo "smoke FAIL: window did not open for $BIN" >&2
    cat "$LOG" >&2
    kill "$PID" 2>/dev/null
    wait "$PID" 2>/dev/null
    exit 1
fi

sleep "$HOLD"

if ! kill -0 "$PID" 2>/dev/null; then
    echo "smoke FAIL: process exited during ${HOLD}s hold for $BIN" >&2
    cat "$LOG" >&2
    exit 1
fi

if [[ -n "${SMOKE_SHOT:-}" ]]; then
    if command -v grim >/dev/null 2>&1; then
        if grim "$SMOKE_SHOT" 2>/dev/null; then
            echo "smoke: screenshot $SMOKE_SHOT"
        else
            echo "smoke: grim could not capture $SMOKE_SHOT" >&2
        fi
    else
        echo "smoke: grim not found; skipped screenshot" >&2
    fi
fi

kill "$PID" 2>/dev/null
wait "$PID" 2>/dev/null
echo "smoke PASS: $BIN opened a window and stayed alive for ${HOLD}s"
cat "$LOG"
exit 0
