#!/bin/sh
# The agent's browser's display (specs/049, ADR 0050): a virtual screen
# in this container, so Chromium runs headed, as an ordinary browser,
# with nobody at it. Starts the X server, waits for it, then runs the
# command given on it:
#
#   sesh-browser-display chromium …
#
# The screen is in memory only and listens on its socket in this
# container's /tmp alone: no TCP, no abstract socket (which a shared
# network namespace would share). Nothing reads it but Chromium; the
# live view's pictures come from Chromium over CDP, never from here.
set -eu
# Wider and taller than the window, so the window fits whole.
SCREEN="1280x900x24"
# A screen an earlier start of this container left.
rm -f /tmp/.X99-lock /tmp/.X11-unix/X99
Xvfb :99 -screen 0 "$SCREEN" -nolisten tcp -nolisten local -noreset &
i=0
while [ ! -S /tmp/.X11-unix/X99 ]; do
  i=$((i + 1))
  if [ "$i" -gt 100 ]; then
    echo "sesh-browser: the display didn't start" >&2
    exit 1
  fi
  sleep 0.1
done
export DISPLAY=:99
exec "$@"
