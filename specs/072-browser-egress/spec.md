# Spec: The browser's sockets, ports and forms are held to its rules

- **Feature**: 072-browser-egress
- **Date**: 2026-12-13
- **Threat model**: findings F1 (WebSockets), F2 (address length, hosts
  per run), F7 (what a form sends), F25 (the household's own address,
  ports), F30 (the browser's internals)
- **Decision**: ADR 0070
- **Builds on**: specs/055, specs/056, specs/057

## Why

- **F1.** A page's WebSocket went anywhere public with nobody asked:
  CDP `Fetch` doesn't see one, so the held-send rule of specs/056 didn't
  apply to it.
- **F2.** An agent's address could be 2000 characters long, room for a
  lot of what it read; and nothing kept which hosts a run's browser
  reached.
- **F7.** The submit card showed the site, where the form sends and the
  button, but not what was typed into the form.
- **F25.** The household's own public address counted as public (the
  router's admin page, through hairpin NAT), and the egress port
  connected to any port.
- **F30.** The on-site checks read the page's address from page script,
  a read's fresh context went straight to loopback, and Chromium's
  debugger took a WebSocket from any origin.

## What the person sees

1. A page's WebSocket is a send: it opens only where the page may send
   (an approved submit or login to its host, or the person's own input in
   a takeover). Otherwise it waits, the agent is told, and
   `browser.send` asks as for any other send.
2. The submit card shows **It sends**: each field the form sends and its
   value as the page has it, a password as hidden, and how many values
   the page set itself. If the form changes after the person is asked,
   nothing is sent.
3. Nothing else changes on a card. The audit log has one row a run with
   the hosts the agent's browser reached; while the person drives, only
   a count.

## Requirements

- FR-001 The browser's WebSockets reach the egress port as SOCKS5 (the
  proxy rules' fallback, which Chromium uses for `ws` and `wss`); the
  port asks the session's feature whether the page may send to that
  host, and holds the connection until it says. The browser feature holds
  it with its other sends: `browser.send` lets it go, any other call
  drops it.
- FR-002 `browser.open` and `browser.read` take an address of at most
  1024 characters.
- FR-003 The egress port notes each host it connects to for the agent;
  after each turn of a run the core writes one audit row (`egress`) with
  those hosts (at most 100, then a count). While the person is in control
  of a session of the agent, a connection is counted, not named.
- FR-004 `browser.submit` takes `form`, the token the snapshot gives the
  button. Its check reads the form's fields (the gateway's own read,
  never returned to the agent), keeps them under the token the first time
  and refuses, giving the form a new token, if they differ later. The
  card draws what was kept; the approved submit runs only if the form is
  still what was kept.
- FR-005 The egress port connects only to ports 80 and 443 (a test
  stack's allowed hosts excepted); `browser.open` and `browser.read` say
  so in their own words.
- FR-006 `[gateway] own_addresses` lists the household's own public
  addresses; every public-address check (the egress port, a feature's
  public reach, an address the browser opens) refuses them as the home
  network.
- FR-007 Whether the page is on a site (login, send, submit, upload) is
  read from the browser process (`Target.getTargetInfo`), not from page
  script.
- FR-008 A read's fresh context bypasses the proxy for nothing
  (`<-loopback>`), and Chromium is started without
  `--remote-allow-origins`.

## Out of scope

- Finding the household's public address on its own: it is the
  operator's to set (an outside service would be needed to learn it).
- Miniflux's own fetches (F25's third part): the stack's.
- A cap on the length of the page's own requests' addresses.
