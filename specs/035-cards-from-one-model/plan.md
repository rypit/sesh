# Implementation Plan: Cards from one model

**Branch**: `claude/focused-dijkstra-pmsg4i` | **Date**: 2026-12-04 | **Spec**: [spec.md](spec.md) | **ADR**: 0041

**Input**: Feature specification from `specs/035-cards-from-one-model/spec.md`

## Summary

Every card is built from one typed model in the gateway, rendered by
one module through one escape, and run by one script. Its style is
built on Open WebUI's own theme variables and control sizes, and an
operator stylesheet sesh ships (`custom.css`) gives every frame Open
WebUI's light or dark setting and any install-wide theme. Cards that
show the person's data give the agent a bounded summary of it. On that
base: the calendar agenda card, the mail draft card (whose Send is the
person's approval of that draft), and the `create-card` skill. Three
fixes from the research ride along, and every card gets committed,
deterministic screenshots from mock fixtures.

Six parts, in this order: **A** the model and the style (no card moves
yet), **B** the summaries, **C** the nine cards move onto the model,
**D** the theme stylesheet, **E** the agenda and draft cards, **F** the
fixes, the skill and the docs, **G** the fixtures and screenshots. A and F's fixes can go first; B stands
alone; C needs A; E needs A and B; G needs A, and grows with C and E.

## Technical Context

**Language/Version**: Rust (workspace edition, `#![forbid(unsafe_code)]`); the card script is plain browser JavaScript inlined by the gateway (ADR 0002: inside the untrusted browser, not the trusted plane)

**Primary Dependencies**: none new (research R2). axum, serde_json as today

**Storage**: none new; no schema step (`SCHEMA_VERSION` 10)

**Testing**: `cargo test`, `make screenshots-check` (unit: the model, the escape, every card, `every_frame_in_the_chat_is_a_card` extended), stack tests one at a time, the eval's `inject-calendar`/`inject-mail`, screenshots in Open WebUI

**Target Platform**: the gateway's approvals listener (:7002), framed in Open WebUI v0.13.5 (pinned); Chromium and Firefox

**Project Type**: web service (gateway pages) plus Compose configuration

**Performance Goals**: a card's shell under 8 KB with the shared style and script; `/state` answers as today

**Constraints**: no change to who may frame a card (ADR 0037); every word on a card the gateway's except `Outside` text; no link, script or event attribute in any card; usable at 358 px

**Scale/Scope**: 11 card kinds; 5 show methods; one stylesheet

## Constitution Check

*GATE: before Phase 0, and again after Phase 1. Passes.*

- **I (control plane)**: cards are the control plane's own pages;
  every action still runs in the gateway's handlers with the owner from
  the grant. The card script runs in the person's browser and decides
  nothing.
- **II (one way out)**: no new route. The agenda and draft cards reach
  Google only through `connectors/google.rs` (VIII).
- **III (no secrets to agents)**: summaries carry no secret or login
  (FR-004); `browser.logins`' summary is host names only.
- **IV (isolation)**: each card and summary is the grant owner's alone;
  negative tests: another person's grant, a draft id not theirs, a
  focus not theirs.
- **V (side effects need approval)**: the draft card's Send *is* the
  human yes on the exact action (the draft as re-read), audited first,
  no standing rule; Discard is the person's own change, audited first.
  Agents gain no new change.
- **VI (agent content never trusted)**: agent and outside text reach a
  card only as `Outside` (escaped, marked, never a word, label or
  button) and reach the agent only inside the untrusted envelope. The
  operator's `custom.css` is configuration, never agent-written
  (FR-014).
- **VII (local-first)**: no new outside reach; the gateway serves no
  font or asset from elsewhere.
- **VIII (adopt before build)**: a template library was weighed and not
  adopted (R2: the escape must be ours; ~200 lines). Google stays
  behind `connectors/google.rs`; Open WebUI's configuration stays in
  `crates/sesh-cli/src/webui.rs` and `deploy/compose.yaml` (the map in
  `principles.rs` unchanged, the stylesheet added to what `webui.rs`
  owns).
- **X (executable guarantees)**: every rule has a test (FR-025),
  including the extended frame check over `/state` and the doctor's
  theme-variable check.

ADR 0041 records: summaries amend ADRs 0037, 0039, 0040; the card
model and the one escape; the stylesheet and `/theme.css`; Send on the
draft card as a second way to say yes to a send.

## Project Structure

### Documentation (this feature)

```text
specs/035-cards-from-one-model/
├── spec.md
├── plan.md            # this file
├── research.md        # R1–R10
├── inventory.md       # the cards today (research input)
├── data-model.md      # Card, Block, Words/Outside, CardKind, summaries
├── contracts/
│   ├── card-page.md   # shell, /state, data attributes, /theme.css, checks
│   └── methods.md     # show summaries, calendar.show, mail.draft, draft card actions
├── quickstart.md
├── contracts/screenshots.md  # fixtures, file names, make targets, CI job
├── checklists/requirements.md
└── tasks.md           # /speckit-tasks
```

### Source Code

```text
crates/sesh-gateway/src/pages/
├── card/                  # replaces card.rs
│   ├── mod.rs             # Card, Block, Row, Action, CardKind, address(), page(), shell
│   ├── words.rs           # Words, Outside, Line, the one escape (from approvals::render::text_html)
│   ├── render.rs          # Card → HTML
│   ├── style.css          # the shared style on Open WebUI's variables (include_str!), icon codepoints
│   └── card.js            # CARD_JS (include_str!)
├── agenda_card.rs         # new: /agenda-card/{grant}
├── draft_card.rs          # new: /draft-card/{grant}
├── approve.rs, my_memories.rs, schedules_card.rs, my_schedules.rs,
│   logins_card.rs, credential_card.rs   # each card's definition, its handlers unchanged
└── mod.rs                 # framed_page (two prefixes), GET /theme.css, the extended check
crates/sesh-gateway/src/
├── approvals/render.rs    # text_html moves to card/words.rs; the full page reuses it
├── browser/live_view.js   # the stream script alone; the card is card::live_page
├── connectors/{memory,schedule,google}.rs, browser/mod.rs   # summaries; calendar.show; draft card note
├── relay.rs, relay/lines.rs, relay/turns.rs   # the two new card kinds, SHOWN/SHOWN_DRAFT
└── google.rs              # drafts.get/send/delete, behind connectors/google.rs's functions
crates/sesh-cli/src/
├── webui.rs, webui/switches.txt   # THEME_VARS; doctor's webui-features checks them and custom.css
└── up/compose.rs          # mounts the operator's custom.css into Open WebUI and the gateway
deploy/
├── compose.yaml           # the two read-only mounts
└── webui/custom.css       # the default: the colour-scheme rule; `sesh init` copies it to the data dir once
crates/sesh-stub-llm/src/main.rs   # [agent:show-calendar], [agent:draft]; show steps stay brief
.claude/skills/create-card/SKILL.md
crates/sesh-gateway/src/pages/card/fixtures.rs   # mock fixtures (and the hostile ones)
crates/sesh-gateway/examples/card-gallery.rs     # fixtures → self-contained HTML
crates/sesh-gateway/assets/card-icons.{woff2,LICENSE,SOURCE}   # Material Symbols subset (R12)
scripts/subset-icons.py    # makes the subset by hand from the pinned upstream font
scripts/card-gallery/{package.json,package-lock.json,shoot.mjs}   # pinned Playwright
docs/screenshots/cards/<connector>/*.png
Makefile                   # screenshots, screenshots-check (pinned Playwright image)
.github/workflows/ci.yml   # the card-screenshots job
```

**Structure Decision**: the card model is a module of the gateway's
`pages`, beside the cards it draws; the style and script are files
included at compile time so they are reviewable as CSS and JS. The
operator's `custom.css` lives in the data directory (instance
configuration, ADR 0003), with the default shipped in `deploy/`.

## Design notes

- **Moving a card** keeps its routes, grants, handlers and audit rows;
  only the code that writes its HTML and script changes. Order:
  logins, Google, note, site and task login, schedules, memory,
  approval (its full page shares `render.rs` and keeps its look), live
  view (style and script shell only; its stream code stays).
- **The memory and schedules pages** (`/memories/`, `/schedules/`)
  share their rows with the cards; they take the card blocks too, in a
  full-page layout, so a rule stays in one place.
- **`/theme.css`** is served from the approvals listener, the cards'
  own origin, so `style-src 'self'` covers it with no change to
  `frame-ancestors`.
- **The summary's untrusted envelope** is `mcp::UNTRUSTED_HEADER`, the one every outside read already
  carries; summaries reuse it, no new wrapper.
- **The draft digest** is a SHA-256 of the draft's to, cc, subject and
  body as read, never stored or logged; it only binds Send to what was
  shown.

## Complexity Tracking

No constitution violations to justify.
