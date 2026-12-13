# Plan: The browser's sockets, ports and forms

## Constitution Check

- I, II: the egress port stays the browser's one way out; WebSockets now
  pass the same gate as the page's other sends. Complies.
- III: a password field's value never leaves the page: `page.js` gives
  only whether it is filled; a hidden field only counts. Complies.
- IV, V: the submit card shows what is sent; a WebSocket waits for a yes.
  Strengthened.
- VI, VII, VIII, IX: no change. No new dependency.
- X: each rule has a test (below).

## Changes

- `core/egress.rs`: SOCKS5 on the same listener (first byte 5); a
  `Gate` (the kernel) asked for a socket's send and told each host
  reached; ports 80 and 443 only. `Contacts`: hosts by agent.
- `core/sessions.rs`, `core/declare.rs`: `Screen::send` (the feature's
  answer for a socket); the kernel's `Gate` and the audit row after a
  turn (`core/hooks.rs`).
- `core/outside.rs`: the household's own addresses are not public.
- `features/browser`: `cdp.rs` holds a socket with the page's sends,
  reads the address from `Target.getTargetInfo`, gives the read context
  `<-loopback>` and the proxy rules; `page.js` gives each submitting
  form a token (`form`) and reads its fields for the gateway (`form`,
  `renew`); `actions.rs` keeps a form under its token, draws it on the
  card (`about_submit`) and checks it before the submit; addresses of at
  most 1024 characters; a refused port in its own words.
- `deploy/browser/start.sh`: the proxy rules with the SOCKS fallback; no
  `--remote-allow-origins`.
- `sesh-core`: `GatewaySettings::own_addresses`.

## Tests

- `core/egress.rs`: a SOCKS5 connection is the gate's to allow; a port
  other than 80 and 443 is refused; each host reached is told.
- `core/hooks.rs` (Postgres): after a turn the hosts are one audit row;
  while the person drives, only a count.
- `core/outside.rs`: an own address is not public.
- `features/browser/tests.rs` (fake Chromium): a held socket is listed,
  let go by `browser.send`, dropped by another call; the submit card
  shows the values and a hidden password; a changed form is refused
  before and after the yes; a long address is refused; the read
  context's bypass list; on-site checks follow the browser's address.
- `tests/browser_chrome.rs` (real Chromium, CI's stack matrix): a
  WebSocket to a host not open is held until let go; the `form`
  op reads a typed value and masks a password; the debugger is reached
  without `--remote-allow-origins`.
- `sesh-cli`: `start.sh` has no `--remote-allow-origins` and has the
  SOCKS fallback.
