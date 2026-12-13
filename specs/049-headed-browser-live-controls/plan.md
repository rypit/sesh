# Implementation Plan: A headed browser the person can really drive

**Branch**: `claude/headed-browser-live-controls` | **Date**: 2026-12-12 | **Spec**: [spec.md](spec.md) | **ADR**: [0050](../../docs/decisions/0050-a-headed-browser-the-person-can-drive.md)

## Summary

Three changes on one seam.

1. The browser image gains Xvfb; `deploy/browser/display.sh` starts
   the display and then Chromium on it, headed. The gateway sizes the
   window around a 1280 by 800 page and brings it to the front, sends
   a new window's address to the one page, and dismisses a page's
   dialogs.
2. The session model's `Input` grows to a fixed set that lets a
   person use a browser (move, press, release, wheel, text, key with
   modifiers, editing command, back, forward, reload, address).
   `Screen::input` answers with a refusal in the feature's words. The
   larger window gains an address bar and passes the new inputs on.
3. `Watching` carries marks beside its pictures: a point and the
   session's address. The browser's seam sends them; the live view
   draws a pointer over the picture.

## Technical Context

**Language/Version**: Rust (the gateway); the live view's two scripts (`live_view.js`, `live_control.html`), plain JavaScript with no dependency; a POSIX shell script in the image

**Primary Dependencies**: none new in the gateway. The image gains Debian's `xvfb`.

**Storage**: none

**Testing**: the core tier (`core/sessions/tests.rs`, a screen faked at the seam), the feature tier (`features/browser/tests.rs`, CDP faked), the real-browser test (`crates/sesh-gateway/tests/browser_chrome.rs`, run by `browser_chrome_stack`), the CLI's Compose tests, the card check and the card screenshots

**Constraints**: the core names no feature; nothing is evaluated in a page but `page.js`; no typed text, address or point in the audit log; the conformance walk passes untouched

## Decisions

- **P1 The display is a wrapper, not part of `start.sh`.**
  `sesh-browser-display <command…>` starts Xvfb (`:99`, 1280x900x24,
  `-nolisten tcp -nolisten local`), waits for its socket and runs the
  command with `DISPLAY` set. `start.sh` runs Chromium through it;
  the real-browser test runs the image's Chromium through it too, so
  what is tested is what is shipped.
- **P2 The window is sized by the gateway** in `Page::open`:
  `Browser.getWindowForTarget`, `Page.getLayoutMetrics`, then
  `Browser.setWindowBounds` by the difference to 1280 by 800, then
  `Page.bringToFront`. Each is best-effort: a browser that can't
  answer still works at the size it has. The flag `--window-size` is
  only a start.
- **P3 `Input`** (core):
  `Move { fx, fy }`, `Down { fx, fy, button, count, mods }`,
  `Up { … }`, `Scroll { fx, fy, dx, dy }`, `Text`, `Key { key, mods }`,
  `Edit(Edit)`, `Back`, `Forward`, `Reload`, `Go(String)`.
  `Button` is `Left | Right`; `count` is 1 to 3; `Mods` is
  `{ shift, alt, command }`; `Edit` is `SelectAll | Copy | Cut | Undo
  | Redo`. `Click` goes: sesh is built as if fresh. An address is cut
  at `ADDRESS_MAX` (2048) and holds no control character.
- **P4 `Screen::input` returns `Result<(), Words>`.** The core sends
  a refusal to the window that asked as `{"type":"refused","error"}`
  and counts it. Only navigation refuses.
- **P5 `Mark`** (core): `Pointer { fx, fy, click }` and
  `Place(String)`. `Watching` gains `marks` (a broadcast receiver)
  and `place` (where it is now). The socket sends a point to every
  window as `{"type":"pointer","fx","fy","click"}`, and the place
  only to the larger window as `{"type":"place","place"}`, bounded
  by `place_message`.
- **P6 The browser's seam sends the marks.** `Page::click_at` (the
  agent's click and a login's) and a new `Page::point` (a field the
  agent types in: `page.js`'s `focus` now returns the field's centre)
  send a point as a fraction of the viewport; the person's `Move` and
  `Down` send theirs. `Page.frameNavigated` (the main frame) and
  `Page.navigatedWithinDocument` send the place.
- **P7 The person's navigation** is in the seam (`Page::go`,
  `Page::history`, `Page::reload`) and checked in the feature
  (`sites::typed` for the bar's text, `sites::check_url` for a
  history entry). `Page.navigate` is sent and not waited for past its
  answer in a task of its own, so a slow page never holds the
  window's socket.
- **P8 The held button is the page's state**: `Down` sets it, `Up`
  clears it, `Move` sends it (`buttons`), and the agent's own click
  clears it, so a takeover that ends mid-drag leaves nothing held.
- **P9 A new window**: `Target.setDiscoverTargets`; a `page` target
  whose opener is the agent's page is closed, and its address (read
  from `Target.getTargetInfo`, a short wait for it to be set) opened
  in the one page if `check_url` lets it. A read's fresh context has
  no opener and is left alone.
- **P10 A dialog**: on `Page.javascriptDialogOpening`,
  `Page.handleJavaScriptDialog` with `accept` only for
  `beforeunload`.
- **P11 The pointer on the card** is one element the model draws in
  `Block::Live` (`<span id=pointer class=pointer hidden>`), placed by
  the stream through the CSSOM (no inline style in markup). Its rules
  are the live view's own sheet, `cards/model/live.css`
  (`LIVE_STYLE`), carried only by the live view's shell, its larger
  window and its stills: `style.css` has a size it must stay within,
  and no other card should pay for a pointer. The gallery's stills show it in the
  at-work and taken-over states, so the screenshots change.
- **P12 The larger window** keeps its one script and its policy. The
  picture sits in a focusable stage with the pointer over it. Moves
  are sent at most every 40 ms. While its person is in control it
  draws their pointer itself, at once, and ignores the echo.
- **P13 Audit**: `Inputs` gains `edit`, `go` and `refused`; a move
  and a release are not counted.

## Constitution Check

| Principle | |
| --- | --- |
| I, II | Complies. The agent gains no tool and no route; the browser's one network and the egress port are unchanged. |
| III | Complies. The gateway stores, logs and returns nothing the person types; a login typed in a takeover goes only to the page (ADR 0050 d9). |
| IV, V | Unchanged: the live view's grant binds the person, the agent and the feature; input only from the window in control. |
| VI | Complies. The address is outside text, bounded, shown only as a field's value; a page's text reaches nobody as instructions; no page content reaches the person's clipboard. |
| VII | Complies. The home network stays refused for the person's navigation (the check, then the egress port). No search engine is called. |
| VIII | Complies. CDP is still spoken only by `features/browser/cdp.rs`; the core names no feature; Xvfb is reached by no module of the gateway. |
| IX | Complies. Debian's packages; nothing of Chromium is patched. |
| X | Test-first at each tier; the real-browser test runs the image headed. |

## Project Structure

```text
deploy/browser.Dockerfile, deploy/browser/{start.sh,display.sh}
crates/sesh-gateway/src/core/sessions.rs            Input, Mark, Watching, the socket
crates/sesh-gateway/src/core/sessions/tests.rs
crates/sesh-gateway/src/core/cards/{live_view.js,live_control.html}
crates/sesh-gateway/src/core/cards/model/{mod.rs,render.rs,live.css}
crates/sesh-gateway/src/features/browser/{mod.rs,cdp.rs,sites.rs,actions.rs,page.js,tests.rs}
crates/sesh-gateway/tests/browser_chrome.rs
crates/sesh-cli/src/up/{compose.rs,mod.rs}, crates/sesh-cli/tests/stack/
docs/decisions/0050-…, docs/architecture/, docs/screenshots/cards/
specs/037-features-and-core/{contracts/core.md,ledger/}
```

## Complexity Tracking

None.
