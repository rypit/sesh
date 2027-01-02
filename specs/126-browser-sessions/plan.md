# Implementation Plan: Each browser session has its own card, and ends

**Branch**: `claude/project-thread-8p7z7j` | **Date**: 2026-12-30 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/126-browser-sessions/spec.md`

## Summary

A browser session becomes a record the core keeps: one run's use of an
agent's session, with an id, a start and an end (`sessions`, a new
owner-scoped table written only by `core/sessions/life.rs`). The id is
what a live view names from now on: the effect a browser call returns,
the delivery's key on the run, the card grant's `about` and the
socket, where today each names only the agent and so every card showed
the agent's one page as it is now. A session is started where a run
takes the page (`SessionHandle::wait`) and ended by one function,
called by a core job that reads the stored runs every two seconds, by
the next work to take the page, by the person's "Stop", and at the
gateway's start. At its end the core asks the feature's screen for the
page as it is (three new calls on the `Screen` seam: `last`, `close`,
`again`), keeps the last picture on the gateway's volume
(`core/blobs.rs`) and the site and address in the row, and tells the
session's open windows over the socket they already hold; the card
then draws itself as ended, with the kept picture sent over that same
socket, a line of fixed words and "Start again". "Stop" ends a session
and refuses the agent's browser calls for the rest of that run; "Start
again" makes the same card live as the person's own session, on the
page as it was left or on the kept address opened as an address the
person typed. The browser keeps its one page; a page for each chat and
run is spec 127. ADR 0119 records it.

## Technical Context

**Language/Version**: Rust (workspace edition and toolchain as on
main), `#![forbid(unsafe_code)]`; the live view's script and the larger
window's page in plain JavaScript (the one card script of its own).

**Primary Dependencies**: tokio, tokio-postgres, axum (WebSocket), url;
all in the workspace. No new crate.

**Storage**: Postgres (one new core table, `sessions`, in schema step
1); the gateway's volume through `core/blobs.rs` (a core folder
`sessions`: one JPEG a kept picture, at most 1 MiB, at most 200 a
person).

**Testing**: `cargo test` (`core/sessions/tests.rs` with its fake
screen; the browser's feature tests with its fake Chromium; the
conformance walk and the card gallery's tests in `sesh-features`;
`principles.rs` and `specs.rs` in `sesh-cli`); `node --test
app/test/*.test.js`; `make screenshots-check`; the real browser in
`browser_chrome_stack`.

**Target Platform**: the home server's Compose stack (Linux
containers); the card in the chat app's frame on a phone or computer.

**Project Type**: web service with cards (the gateway) and one adopted
browser an agent.

**Performance Goals**: a card turns from live to ended within 3
seconds of its turn ending (SC-002); no turn slower than today (a
session's start is one insert; the tender reads nothing while no
session is live).

**Constraints**: built as if fresh (ADR 0043 d30); the core names no
feature; no address in a card, an audit row, a log line or an agent's
result; the card's HTML carries no `src`; `live.css` under 1024 bytes,
`style.css` under 13 KB; one `ws.send(` in the stream; every card
state within one phone screen.

**Scale/Scope**: one new core module (`core/sessions/life.rs`) and the
session model's rework (`core/sessions.rs`), the card's two scripts,
four touch points in the core (`effects.rs` unchanged in shape,
`cards/mod.rs`, `chats/mod.rs`, `runs/mod.rs`, `deferred.rs`), the
browser's screen (`features/browser/lib.rs`, `cdp.rs`), one setting,
eight new pictures' worth of gallery states, ADR 0119 and the
documents that describe the live view.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Complies? | How |
| --- | --- | --- |
| I. The control plane is the only trusted zone | Yes | A session's record, its end and what is kept are the gateway's alone. The picture and the place come from the untrusted browser: the picture is bounded bytes shown only as an image, the place is kept as a checked host name and a bounded address that is never shown; nothing either says is acted on. |
| II. One way out | Yes | No new route out. "Start again" opens an address through the browser's own checks (`sites::typed`) and the egress port, as a takeover's address does. |
| III. Agents never see secrets | Yes | An agent gets no picture, site or address; it is told only that its owner stopped the session, in fixed words. Logins are untouched. |
| IV. Per-user isolation | Yes | `sessions` is owner-scoped under forced row-level security; a grant's session is read under the grant's owner; pictures are in the owner's folder of the blob store. Negative tests: another owner's grant, socket and "Start again" (SC-008). |
| V. Side effects need approval | Yes | Nothing new is done on the agent's word. "Stop" and "Start again" are the person's own presses on their own card; every approval the browser asks today still asks (FR-020). |
| VI. Agent-authored content never becomes trusted implicitly | Yes | A page's picture and address are outside content: stored as data, drawn through the card model (`Slot::Host`, an image), never a label, a button, a link or words to the agent. |
| VII. Local-first | Yes | The kept picture and address stay on the home server, in the gateway's volume and database, and go with the chat. No telemetry. |
| VIII. Adopt before build | Yes | No new component. Chromium is still reached only through `features/browser/cdp.rs`; the core reaches it only through the declared `Screen`. |
| IX. Swappable inference | Yes | Unchanged. |
| X. Every guarantee is executable | Yes | Each FR has a test (tasks.md); the isolation rules have negative tests; the state's words are held to `core/sessions/life.rs` by `a_states_words_live_in_its_module`. |
| XI. sesh knows what it did | Yes | "Stop" is not made without its audit row; "Start again" is an audited step with its outcome; an ending by itself is noted. No row holds an address. |
| Threat model | Amended | A page's last picture and address are new household data in the gateway's store, kept after the work that made them: ADR 0119 adds them (who may read them, that an agent never does, when they go). ADR 0050 d6 is amended: the small card may show an ended session's site as a checked host name. |

Post-design re-check (after Phase 1): unchanged.
`contracts/session-card.md` puts no address on a card and takes no
owner, agent or session from a request (all three are the grant's);
`data-model.md` keeps the address in the row only, with rights no wider
than `life` needs; `contracts/screen-seam.md` gives the core nothing of
the feature's but bytes and one bounded line.

## Project Structure

### Documentation (this feature)

```text
specs/126-browser-sessions/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── session-card.md   # the card by state, its buttons, its socket, the agent's words
│   └── screen-seam.md    # Screen::last, close, again; cx.session()
├── checklists/
└── tasks.md
```

ADR: `docs/decisions/0119-a-browser-session-is-a-record-with-an-end.md`,
written in its task (it names this spec; this plan and the tasks name
ADR 0119).

### Source Code (repository root)

```text
crates/sesh-gateway-core/src/
├── tables.rs               # sessions: DDL, owner_tables, rights (R3, data-model.md)
├── sessions.rs             # Live.current/last/turn/ended; wait() starts a session; opened() names it;
│                           #   Screen::last/close/again; live_link/live_of by session; live_card by state;
│                           #   live_stop, live_again; the socket's ended path; fixtures for the ended card
├── sessions/life.rs        # new: the one reader and writer of sessions; its state's words; start, end,
│                           #   again, stopped_in, of_chat, of_runs, pictures over the limit
├── sessions/tests.rs       # the fake screen gains last/close/again; the new tests
├── cards/live_view.js      # ended; keeps its picture across a redraw; no click-to-open without "Open"
├── cards/live_control.html # ended; "Stop"
├── cards/mod.rs            # card_address passes the delivery's key; act_on_card: stop, again
├── kernel/mod.rs           # Settings::session_unwatched; recover(): live rows end as restarted
├── deferred.rs             # the tender, every 2 s
├── chats/mod.rs            # a chat's delete removes its sessions and their pictures
└── runs/mod.rs             # prune_runs removes pruned runs' sessions and their pictures
crates/sesh-core/src/lib.rs # [gateway.browser] unwatched_secs (R10)
crates/sesh-gateway/src/main.rs # the setting's mapping
crates/features/browser/src/
├── lib.rs                  # Screen for the browser: last, close, again
├── cdp.rs                  # Page::shot (a fresh picture), Page::blank, Page::again
└── tests.rs                # the fake Chromium's screenshot and blank page; the new tests
crates/features/browser/tests/browser_chrome.rs   # the same three against real Chromium
crates/sesh-features/src/together/cards.rs        # the gallery's new states
crates/sesh-cli/tests/principles.rs               # STATES: sessions
.github/workflows/ci.yml                          # card-screenshots: sessions.rs and sessions/ in its paths
docs/screenshots/cards/browser/live*              # drawn again (make screenshots)
docs/decisions/0119-…md, docs/decisions/README.md, the status lines of ADRs 0014, 0043, 0050, 0077
docs/architecture/solutions-architecture.md       # sessions; the browser driver
specs/037-features-and-core/contracts/core.md §7a, vocabulary.md (Session), ledger/checks.md
AGENTS.md                                         # the core's map: sessions; the browser's rule
```

**Structure Decision**: the session's life is the core's, beside the
session model it extends (`core/sessions.rs` and a child module for
its rows), because a session is the core's concept (ADR 0043 d12) and
the core names no feature. What a page is, how its picture is taken
and what "again" means for a browser stay in the browser's crate,
behind the `Screen` seam.

## Complexity Tracking

No violation to justify.
