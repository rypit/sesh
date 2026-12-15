# Spec: What the browser left open after specs/072 and specs/074

- **Feature**: 079-browser-leftovers
- **Date**: 2026-12-15
- **Threat model**: findings F1 (what a page sends), F2 (what an
  address carries). Part of #162.
- **Decision**: none new; ADR 0070 d1 and ADR 0072 hold, made tighter.
- **Builds on**: specs/056, specs/072, specs/074

## Why

- **A read's own sends (F1).** `browser.read`'s fresh page paused only
  documents in its main frame. Its scripts' own requests (`fetch`, XHR,
  a beacon), its frames' and its workers' went out with nobody asked.
  The egress port doesn't hold them: it sees only a host for https, and
  holds nothing but a WebSocket.
- **Long addresses (F2).** `browser.open` and `browser.read` take at
  most 1024 characters (specs/072 FR-002), but a page's own GET, HEAD
  and OPTIONS went out whatever their length: a query string can carry
  what the page read, as a POST's body can. And a request of those
  methods that carries a body was let go as if it only fetched.
- **A WebSocket outlives its window (F1).** Once the gate let a socket
  open, the egress port copied both ways until either end closed, so a
  socket opened while the person drove, or while an approved submit or
  login ran, stayed open after that window closed.
- **A new tab let go (F1).** A tab the browser attached to is held until
  the page under it is caught. If none was caught within two seconds,
  the tab was let go, and its page could load before the gateway closed
  it.

## What the person sees

Nothing new on a card. The agent's reply names the sites a page tried to
reach with an address too long, as it names the addresses it was
stopped at.

## Requirements

- FR-001 A read's page has every request paused, as the agent's page
  does, and its frames and workers are attached to as they start and
  paused too. A request that sends (not GET or HEAD, or one with a body)
  is failed; so is a document in a frame for a site the read wasn't
  given, and a request whose address is too long (FR-002). A document
  in the main frame is stopped as before (specs/074 FR-005).
- FR-002 A request of the agent's page, its frames or its workers to an
  http or https address longer than 2048 characters (`REQUEST_URL_MAX`)
  is failed, unless the page may send there now (the person drives, or
  an approved submit or login sends there). Its site is named in the
  agent's next reply (`long_requests`).
- FR-003 A request that carries a body is a send, whatever its method.
- FR-004 The egress port's gate hands back, with a socket it lets open,
  when it closes (`Until`). The port closes the socket then. A socket
  opened while the person drove closes when they hand back; one opened
  while an approved submit or login ran closes when that ends; one the
  person let go with `browser.send` closes when the agent moves on (its
  next browser call but `browser.send`).
- FR-005 A tab the browser attached to whose page isn't caught within
  two seconds is closed, not let go, when it is the agent's (its
  context, or a window some page opened); its address, if it has one,
  is kept as stopped.

## Out of scope

- A socket opened while the person drives isn't closed when their 30
  seconds after an input run out while they still hold the browser:
  it closes when they hand it back. The person is in control then.
- A long address on a `data:` or `blob:` address: neither leaves the
  browser.
- What a read stops in a frame or for a long address isn't named in the
  read's reply: a read returns the page's text only.
