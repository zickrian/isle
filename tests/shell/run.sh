#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 zickrian
# Checks the top bar in the island inside a headless GNOME Shell (49 or newer) with a home, settings and buses of its
# own, so the session it is run from is never touched. Needs gnome-shell, dbus-daemon and glib-compile-schemas.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ISLE="isle@zickrian.github.io"
PROBE="isle-probe@local"
# The shell is stopped after this long (s), done or not.
LIMIT=60

WORK="$(mktemp -d)"
SYSTEM_BUS_PID=""
cleanup() {
    [ -z "$SYSTEM_BUS_PID" ] || kill "$SYSTEM_BUS_PID" 2>/dev/null || true
    rm -rf "$WORK"
}
trap cleanup EXIT

extensions="$WORK/home/.local/share/gnome-shell/extensions"
settings="$WORK/home/.config/glib-2.0/settings"
mkdir -p "$extensions" "$settings" "$WORK/run"
chmod 700 "$WORK/run"
cp -r "$HERE/../../gnome-extension" "$extensions/$ISLE"
cp -r "$HERE/probe" "$extensions/$PROBE"
glib-compile-schemas "$extensions/$ISLE/schemas"
cat > "$settings/keyfile" <<KEYS
[org/gnome/shell]
enabled-extensions=['$ISLE', '$PROBE']
welcome-dialog-last-shown-version='99'

[org/gnome/shell/extensions/isle]
bar-in-island='full'
KEYS

# The shell asks the system bus for logind and the like: an empty one answers.
dbus-daemon --config-file="$HERE/bus.conf" --fork --print-address=3 --print-pid=4 3> "$WORK/address" 4> "$WORK/pid"
SYSTEM_BUS_PID="$(cat "$WORK/pid")"

log="$WORK/log"
env -i PATH="$PATH" HOME="$WORK/home" XDG_RUNTIME_DIR="$WORK/run" GSETTINGS_BACKEND=keyfile LANG=C.UTF-8 \
    DBUS_SYSTEM_BUS_ADDRESS="$(head -n1 "$WORK/address")" \
    dbus-run-session --config-file="$HERE/bus.conf" -- \
    timeout "$LIMIT" gnome-shell --headless --wayland --no-x11 --virtual-monitor 1920x1200 > "$log" 2>&1 &
shell=$!
until grep -q 'ISLE-TEST done' "$log" 2>/dev/null || ! kill -0 "$shell" 2>/dev/null; do
    sleep 0.5
done
kill "$shell" 2>/dev/null || true
wait "$shell" 2>/dev/null || true

# The bar taken away is told of in the log.
if grep -q 'Isle: another extension took the top bar' "$log"; then
    echo "ISLE-TEST ok losing the bar is logged" >> "$log"
else
    echo "ISLE-TEST not ok losing the bar is logged" >> "$log"
fi
grep -o 'ISLE-TEST \(not \)\?ok .*' "$log"
if ! grep -q 'ISLE-TEST done' "$log" || grep -q 'ISLE-TEST not ok' "$log"; then
    echo "--- The shell's log:" >&2
    grep -iE 'isle|JS ERROR' "$log" | tail -n 30 >&2
    exit 1
fi
