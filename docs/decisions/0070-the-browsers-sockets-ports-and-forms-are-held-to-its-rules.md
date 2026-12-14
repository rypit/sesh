# 0070. The browser's sockets, ports and forms are held to its rules

- **Status**: Proposed
- **Date**: 2026-12-13
- **Feature**: specs/072-browser-egress
- **Supersedes / Amends**: ADR 0054 (a WebSocket is now held like any other send); builds on ADR 0013 and ADR 0053

## Context

The threat model found five gaps around the agent's browser. A page's
WebSocket went out with nobody asked, because CDP `Fetch` never sees one
(F1). An address could be 2000 characters long, and nothing kept which
hosts a run reached (F2). The submit card didn't show what was typed in
the form (F7). The household's own public address counted as the public
internet, and any port could be reached (F25). The on-site checks read
the page's address from page script, a read's fresh context went straight
to loopback, and Chromium's debugger took a WebSocket from any origin
(F30).

## Decision

1. Chromium sends `ws` and `wss` to the proxy rules' `socks=` fallback,
   which is the egress port itself. The port tells SOCKS5 from HTTP by
   the first byte, checks the address as ever, and asks the session's
   feature (`Screen::send`) whether the page may send to that host. The
   browser holds the socket with its other sends: it opens while the page
   may send there, on `browser.send`'s yes, or not at all once the agent
   moves on. Once open, a socket's messages flow; the yes was for the
   host.
2. The egress port tells the kernel each host it connects to. After each
   turn of a run the core writes one audit row, `egress`, with the hosts
   (100 at most by name, the rest counted). While the person drives a
   session of the agent, a connection is counted and never named.
3. `browser.submit` names the form by a token the snapshot gives. The
   first check reads the form's fields with the gateway's own script and
   keeps them under the token; the card draws what was kept (**It
   sends**), a password only as filled in and a hidden field only
   counted. If the fields change, the form gets a new token and the
   submit is refused; the approved click runs only while the form still
   holds what was kept. The agent never gets the values.
4. The egress port reaches only ports 80 and 443, except a test stack's
   allowed hosts. `[gateway] own_addresses` names the household's own
   public addresses, which every public-address check refuses as the home
   network. The operator sets it; sesh doesn't look it up, since that
   would need an outside service.
5. The on-site checks (login, send, submit, upload) read the page's
   address from the browser process (`Target.getTargetInfo`), and the
   page's script must agree. A read's context bypasses the proxy for
   nothing (`<-loopback>`), as the agent's own browser does. Chromium
   starts without `--remote-allow-origins`: the gateway's CDP client
   sends no `Origin`.
6. `browser.open` and `browser.read` take addresses of at most 1024
   characters.

## Consequences

- A chat or live-update page shows a held `WEBSOCKET` in the agent's
  replies until the person lets it go; a page that keeps reconnecting
  keeps showing it.
- A site on another port (`:8443`) can't be opened.
- A page whose own script changes a visible field after the person is
  asked makes the yes refuse; the agent takes a new snapshot and asks
  again.
- The audit log grows by one row a turn that reached any host.
- Chromium's mapping of WebSockets to the SOCKS fallback is proven only
  by the real-Chromium test in CI's stack matrix.
