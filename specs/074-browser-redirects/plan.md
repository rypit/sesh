# Plan: A page goes only where the person let the agent go

## Constitution Check

- I, II: the egress port stays the browser's one way out; nothing new
  reaches outside. Complies.
- IV, V: the once-a-site ask (specs/055) now holds for every address the
  page goes to, and the held sends (specs/056) for every target of the
  page's. Strengthened.
- VI: a stopped address is outside text, handed to the agent as data.
  Complies.
- III, VII, VIII, IX: no change. No new dependency.
- X: each rule has a test (below).

## Changes

- `features/browser/cdp.rs`: `Page` keeps the sites its main frame may go
  to (set by each agent call) and the addresses stopped; `on_request`
  fails a main-frame document going elsewhere. The browser and the page
  auto-attach, waiting for the debugger: a window is caught before it
  loads; a frame, a worker and a service worker get `Fetch` and their
  requests pass the held sends (each `Held` answered on its own
  session). `read_fresh` pauses its page's documents and stops one going
  elsewhere (`Read::Stopped`). `close_person_sends` ends only the
  person's window.
- `features/browser/actions.rs`: each call gives the page the chat's
  sites and the person's; `open` notes its site first; `finish` names
  what was stopped; `read` stops and re-checks its last address.
- `features/browser/sites.rs`: `covered` and `related`, which `cdp.rs`
  and `actions.rs` share.
- `core/sessions.rs`: `Screen::handed_back`, called before control goes
  back (the window's button or close, and the takeover's time).
- `features/browser/mod.rs`: `Live::handed_back`.

## Tests

- `core/sessions/tests.rs`: the screen is told on each way of handing
  back.
- `features/browser/tests.rs` (fake Chromium): a redirect, a refresh and
  a script's move to a new site are stopped and named, one to a
  subdomain goes on; `open` of a stopped home-network address is refused
  as before; a window is failed before it loads and opened only on a
  site of this chat; a read's redirect is stopped; after hand-back a
  page's POST is held again; a service worker's and a frame's POST are
  held.
- `tests/browser_chrome.rs` (real Chromium, CI's stack matrix): a
  redirect and a meta refresh to a site not allowed are stopped before
  the port sees them; a window to the home network never reaches the
  port; a read's redirect is stopped; a service worker's POST is held.
