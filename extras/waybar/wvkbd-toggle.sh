#!/bin/sh
# Toggle the wvkbd on-screen keyboard from the waybar touch button.
# First tap launches it (visible); each later tap toggles show/hide via
# wvkbd's own SIGRTMIN toggle signal, sent to the exact PID we launched.

BIN=wvkbd-deskintl
command -v "$BIN" >/dev/null 2>&1 || BIN="$HOME/wvkbd/wvkbd-deskintl"

if [ -z "${XDG_RUNTIME_DIR:-}" ] || [ ! -d "$XDG_RUNTIME_DIR" ]; then
    echo "XDG_RUNTIME_DIR is not set; refusing to fall back to /tmp" >&2
    exit 1
fi
PIDFILE="$XDG_RUNTIME_DIR/wvkbd.pid"

pid=""
if [ -f "$PIDFILE" ]; then
    pid=$(cat "$PIDFILE" 2>/dev/null || true)
fi

case "$pid" in
    ''|*[!0-9]*) pid="" ;;
esac

if [ -n "$pid" ] && [ "$pid" -gt 1 ] \
    && [ "$(cat "/proc/$pid/comm" 2>/dev/null || true)" = "wvkbd-deskintl" ] \
    && kill -0 "$pid" 2>/dev/null; then
    kill -s RTMIN "$pid"
else
    "$BIN" &
    printf '%s\n' "$!" > "$PIDFILE"
fi
