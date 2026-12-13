#!/bin/sh
# Starts Chromium for one agent (specs/010 research.md R3-R5).
#   SESH_PROXY    the gateway's egress proxy, e.g. http://gateway-browser-ana:7004
#   SESH_PROFILE  the profile directory (a per-agent volume)
set -eu
: "${SESH_PROXY:?}"
PROFILE="${SESH_PROFILE:-/profile}"
ADDR="$(hostname -i | awk '{print $1}')"
# Chromium runs headed, on this container's own virtual display
# (display.sh; specs/049, ADR 0050): an ordinary browser, not a disguised
# one. It listens for CDP on loopback only (it ignores
# --remote-debugging-address), so socat exposes it on the container's
# address, which is only on the network shared with the gateway.
socat "TCP-LISTEN:9222,bind=$ADDR,fork,reuseaddr" TCP:127.0.0.1:9223 &
# The profile is this container's alone (one volume an agent): a lock an
# earlier container left (a restored backup, a crash) names another host,
# and Chromium would refuse the profile for good.
rm -f "$PROFILE/SingletonLock" "$PROFILE/SingletonSocket" "$PROFILE/SingletonCookie"
exec sesh-browser-display chromium \
  --remote-debugging-port=9223 \
  --remote-allow-origins=* \
  --user-data-dir="$PROFILE" \
  --proxy-server="$SESH_PROXY" \
  --proxy-bypass-list="<-loopback>" \
  --disable-background-networking \
  --disable-component-update \
  --disable-default-apps \
  --disable-domain-reliability \
  --disable-sync \
  --no-first-run \
  --no-default-browser-check \
  --metrics-recording-only \
  --password-store=basic \
  --disable-features=Translate,MediaRouter,OptimizationHints,AutofillServerCommunication \
  --force-webrtc-ip-handling-policy=disable_non_proxied_udp \
  --hide-crash-restore-bubble \
  --window-position=0,0 \
  --window-size=1280,900 \
  ${SESH_BROWSER_FLAGS:-} \
  about:blank
