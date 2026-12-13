---
description: "Task list for spec 049: a headed browser the person can really drive"
---

# Tasks: A headed browser the person can really drive

**Input**: `specs/049-headed-browser-live-controls/` (spec, plan), ADR 0050

**Tests**: test-first (the constitution). `gw/` is `crates/sesh-gateway/src/`. Run one `cargo test` process at a time.

## Phase 1: The session model (the core)

- [x] T001 [US1] `gw/core/sessions/tests.rs`, failing: `input_of` reads each message of the fixed set (move, down, up, scroll with `dx`, text, key with modifiers, edit, back, forward, reload, go) and drops the rest: an unknown button, edit or key, a count past 3 is cut to 3, a point outside the picture is brought in, an address is cut at `ADDRESS_MAX` and loses control characters, an empty one is dropped (FR-011; plan P3).
- [x] T002 [US1] Tests, failing: through the socket, the new inputs reach the screen only from the larger window in control; a refused input is told to that window alone (`refused`) and counted; the audit's `live.input` holds `click`, `scroll`, `text`, `key`, `edit`, `go`, `refused` and never an address or a text (FR-012, FR-017; plan P4, P13).
- [x] T003 [US2] Tests, failing: a `Mark::Pointer` reaches every window as `pointer`; a `Mark::Place`, and the place at the start, only the larger window, bounded and plain (`place_message`) (FR-015, FR-008; plan P5).
- [x] T004 `gw/core/sessions.rs`: `Input`, `Button`, `Mods`, `Edit`, `Mark`, `Watching { marks, place }`, `Screen::input -> Result<(), Words>`, `input_of`, `pointer_message`, `place_message`, `Inputs`, the socket. T001 to T003 pass.

## Phase 2: The browser's seam

- [x] T005 [US1] `gw/features/browser/sites.rs` tests, failing, then `typed`: an address without a scheme is https; `host:port` is a host; another scheme, the home network, credentials, a space and an empty text are each refused in `check_url`'s words (FR-009; plan P7).
- [x] T006 [US1] `gw/features/browser/tests.rs`, failing: each input becomes its CDP calls on the fake: a move (with the held button), a press and release (button, count, modifiers), a wheel with both deltas, a key with its modifiers, each editing command as its Ctrl chord, back and forward through `Page.navigateToHistoryEntry` after the entry is checked, reload, an address through `Page.navigate` after `typed`; a refused address reaches no CDP call and answers with the words (FR-008 to FR-011).
- [x] T007 [US2] Tests, failing: the agent's click, typing and login each send a `Mark::Pointer` at the element as a fraction of the viewport; the person's move and press send theirs; a navigation sends `Mark::Place`, and `watch` gives the place now; no expression but `page.js` is evaluated (FR-015, FR-019; plan P6).
- [x] T008 [US3] Tests, failing: opening a page sizes the window (`Browser.setWindowBounds` by the measured difference) and brings it to the front; a new window's target is closed and its address opened in the one page only if `check_url` lets it; a dialog is dismissed, `beforeunload` accepted (FR-005 to FR-007; plan P2, P9, P10).
- [x] T009 `gw/features/browser/cdp.rs`, `mod.rs`, `actions.rs`, `page.js`: the seam's new calls, the marks, the window, new windows and dialogs. T006 to T008 pass.

## Phase 3: The live view

- [x] T010 [US2] `gw/core/cards/model/render.rs` and the card tests, failing, then the pointer in `Block::Live`, `style.css` (the pointer, its ring), `Streamed.pointer` and the gallery's stills (plan P11).
- [x] T011 [US2] `gw/core/cards/live_view.js`: draws `pointer` messages over the picture; string checks in `sessions/tests.rs` (no `innerHTML`, text only through `say`).
- [x] T012 [US1] `gw/core/cards/live_control.html`: the stage, the address bar with back, forward and reload, every input of the fixed set, the person's own pointer, `refused` and `place`; the hint says a sign-in stays (FR-008, FR-011, FR-016, FR-020). Its string checks in `sessions/tests.rs`.
- [x] T013 `make screenshots`; the changed pictures are committed.

## Phase 4: The container

- [x] T014 [US3] `crates/sesh-cli/src/up/mod.rs` tests, failing, then the image: `deploy/browser/display.sh`, `start.sh` without `--headless`, `deploy/browser.Dockerfile` with `xvfb`; a test that no file of the image names a headless flag and that the display listens on no network (FR-001 to FR-004).
- [x] T015 [US3] `crates/sesh-gateway/tests/browser_chrome.rs`: Chromium started through `sesh-browser-display`; new steps on real Chromium: not headless, focused, 1280 by 800; a drag selects, a double-click selects a word, select all and cut empty a field and undo brings it back; back and forward; a new window opens in the one page; a dialog doesn't hold the page; a mark for a click (SC-005).

## Phase 5: The words

- [x] T016 `docs/decisions/0050-…` and its row in `docs/decisions/README.md`; ADR 0013 and 0014 say they are amended.
- [x] T017 `docs/architecture/solutions-architecture.md`, `diagram.jsx` and `docs/architecture.svg`; `specs/037-features-and-core/contracts/core.md` §7a; the ledger's lines and `checks.md`; `AGENTS.md`.
- [ ] T018 `make check`; `browser_chrome_stack` and the household groups in CI. Done in the session that wrote this: `make check`; the real-browser test's first test built for Linux and run inside this change's image (Chromium headed on the image's display, the install's seccomp profile, no capability), and its second test against the image from this machine; the live view's two pages driven in a real Chromium (the Playwright image) against the core's faked screen, with every input of the fixed set arriving as sent. Not done there: `browser_chrome_stack` as CI runs it (the image on the host's network, which Docker on a Mac doesn't give) and every stack group that starts a stack (a live install runs on that machine).
- [ ] T019 The person reads ADR 0050 and says whether it is accepted, and tries a takeover on their own install after `make images` and `sesh up`.

## Notes

- The tests of T001 to T003 and T005 to T008 were written before the code they check and first run against it once it compiled; none was seen failing for a reason other than not compiling, except the two the first runs caught (a status that raced a refusal in the socket test; a drag across a whole line in the real-browser test).
- The pointer's rules are the live view's own sheet (`live.css`), not part of `style.css`: the shared sheet has a size it must stay within, and the pointer would have taken it past it (plan P11, ADR 0050 d6).
