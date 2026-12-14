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
# Every request goes to the egress port, loopback too; WebSockets go to
# it as SOCKS5 (Chromium sends ws and wss to the `socks=` proxy), so the
# port hands each to the gateway, which holds it with the page's sends
# (specs/072, ADR 0070). No --remote-allow-origins: the gateway's CDP
# client sends no Origin, and no page may drive this browser.
HOSTPORT="${SESH_PROXY#http://}"
exec sesh-browser-display chromium \
  --remote-debugging-port=9223 \
  --user-data-dir="$PROFILE" \
  --proxy-server="http=$SESH_PROXY;https=$SESH_PROXY;socks=socks5://$HOSTPORT" \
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
  about:blank
