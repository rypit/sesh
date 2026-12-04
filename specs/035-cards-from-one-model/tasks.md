---
description: "Task list for feature 035: cards from one model"
---

# Tasks: Cards from one model

**Input**: `specs/035-cards-from-one-model/` (spec, plan, research, data-model, contracts/, quickstart, inventory)

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: required (constitution X, spec FR-025). In every task, the
test named comes first and fails before the code it checks is written.

**Organization**: by user story; plan.md's parts are noted per phase
(A model and style, B summaries, C cards moved, D theme, E new cards,
F fixes/skill/docs, G screenshots). Paths are from the repository root;
`gw/` is `crates/sesh-gateway/src/`.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependency on an unfinished task)
- **[Story]**: the user story (US1–US6) a task serves

---

## Phase 1: Setup

- [x] T001 ADR 0041 in `docs/decisions/0041-cards-from-one-model.md` (status Accepted; amends ADRs 0037, 0039, 0040): show methods return summaries; one card model, `Words`/`Outside` and one escape; no template library (research R2); the shared style on Open WebUI's variables, `custom.css` mounted read-only and served as `/theme.css`, no change to `frame-ancestors`; Send on the draft card as the person's approval of that draft; deterministic screenshots committed by the person. Add it to `docs/decisions/README.md` if that index exists; spec status "Planned".

---

## Phase 2: Foundational (blocks every story) — plan part A, and part F's fixes

**Purpose**: the card model, the one escape, the shared style and script, the fixture shape, and the frame check that all later tasks extend. No card moves yet.

- [x] T002 [P] Test first in `gw/pages/credential_card.rs` tests: declining on the Google card with an audit log that refuses writes leaves the consent link usable and settles nothing; then fix `google_card_decline` to audit first and stop on failure (spec FR-021).
- [x] T003 [P] Test first in `gw/browser/live.rs` tests: the live view's response carries a nonce'd `script-src`, `base-uri 'none'` and `form-action 'none'`; then give `live_view.html` the nonce and the policy (spec FR-023).
- [x] T004 Tests first in `gw/pages/card/words.rs`: `Words` (data-model.md `Words`) can't be built from a `String`; `Outside::new` (data-model.md `Outside`) bounds to its maximum and renders `& < > " '` escaped, every hidden and direction character from `approvals::render`'s list as its visible marker, inside `<bdi dir=auto>`; `Line` mixes both. Then create `gw/pages/card/words.rs` by moving `approvals::render::text_html` there as the one escape; `approvals/render.rs` and `pages::escape`'s callers use it; delete `pages::escape`.
- [x] T005 Tests first in `gw/pages/card/render.rs`: each `Block` of data-model.md's table renders to the expected HTML; `Action` (data-model.md `Action.verb`, `Action.style`, `Action.target`) renders `data-act`, `data-collect`, `data-danger`/`data-ask`/`data-go`/`data-keep`, `data-replace`; `Row` (data-model.md `Row.id`) renders `data-id`; `Card.poll` renders `data-poll`; no rendering of any card holds `<a `, `<script`, an `on…=` attribute or a `style=` from outside text. Then write `gw/pages/card/mod.rs` (`Card`, `Block`, `Row`, `Action`, `CardKind` with data-model.md `CardKind` prefix, grant and lifetime, `address()`) and `render.rs`; `card.rs` becomes `card/mod.rs` keeping today's constants until the cards move.
- [x] T006 `gw/pages/card/style.css` (included with `include_str!`): Open WebUI's variables with their fallbacks and mixes (research R6), the R8 tokens for light and dark, `color-scheme: light dark`, an explicit background, the blocks' classes, buttons 28 px (`.sm` 24, the memory card's 36 kept, specs/031 SC-005), usable at 358 px. Test: `card::STYLE` declares every name in `webui::THEME_VARS` (T026) and under 6 KB.
- [x] T007 `gw/pages/card/card.js` (included, inlined with the page's nonce): contracts/card-page.md's data attributes: load `/state` with the fragment's secret, draw, act, collect, two-tap danger, replace, poll, `<time>` in the person's locale, keep `details[data-k]` open, tell the height. Test in `gw/pages/card/mod.rs`: the shell carries exactly one script, the nonce'd `CARD_JS`, and `<meta name=color-scheme content="light dark">`.
- [x] T008 `gw/pages/card/fixtures.rs`: the `Fixture` type and `NOW` (contracts/screenshots.md), `all()` empty for now, and `hostile()` (markup, a link, `javascript:`, every hidden and direction character, an injected instruction) for the frame check.
- [x] T009 Extend `every_frame_in_the_chat_is_a_card` in `gw/pages/mod.rs` (spec FR-022): for every prefix, also load the card's `/state` with a hostile fixture's data and fail on `<a `, `<script`, an `on…=` attribute, unescaped `<` from outside text or an unmarked hidden character. Cards not yet moved are listed as temporary exceptions, each removed by its task in Phase 7.

**Checkpoint**: the model renders and is tested; nothing a person sees has changed.

---

## Phase 3: User Story 1 — The agent knows what the card shows (P1) — plan part B 🎯 MVP

**Goal**: `memory.show`, `schedule.show` and `browser.logins` return a bounded summary and the new note.

**Independent Test**: each show method in the owner's chat turn returns contracts/methods.md's shape with data-model.md's summary rows; refused elsewhere with no summary; logins name hosts only.

- [x] T010 [P] [US1] In `gw/relay/lines.rs`: `SHOWN` becomes contracts/methods.md's text; tests that it says "short reply", "don't describe, list, link to or repeat" and "answer anything else", and no "nothing of what is on it comes to you".
- [x] T011 [US1] Shared summary builder in `gw/connectors/mod.rs`: bounds (data-model.md "Summary" bounds: 40 rows, 300 characters a text, 8 000 in all) and `left_out`; outside parts wrapped with `mcp::UNTRUSTED_HEADER`. Tests: bounds, `left_out`, the header present, no secret-shaped field passes (FR-004).
- [x] T012 [P] [US1] Tests first, then `gw/connectors/memory.rs` `show`: summary rows `{id, text, profile}` (data-model.md Summary `memory.show`); refused outside the owner's chat turn with no summary.
- [x] T013 [P] [US1] Tests first, then `gw/connectors/schedule.rs` `show`: `schedules` and `tasks` rows (data-model.md Summary `schedule.show`); a person's other agents' schedules included only as today's card shows them.
- [x] T014 [P] [US1] Tests first, then `gw/browser/mod.rs` `logins`: `sites` as validated host names only (data-model.md Summary `browser.logins`); a test that no login, username or password shape ever appears.
- [x] T015 [US1] Tool descriptions of the three methods in their connectors end "…and the card speaks for itself."; `every_method_declares_its_effect` unchanged (still reads).
- [x] T016 [US1] The stub in `crates/sesh-stub-llm/src/main.rs`: `[agent:show-memories]` and the others still reply "There you are."; a new step `[agent:forget-shown]` forgets an item by the id from the previous show's summary with no lookup call (SC-001); `no_step_ever_pastes_a_tool_result` covers the summaries.
- [ ] T017 [US1] (written and compiled; runs in CI) `crates/sesh-cli/tests/stack/memory.rs` and `schedule.rs`: the show call's result carries the summary; `[agent:forget-shown]` forgets the right memory in one call. Run `memory_stack`, `schedule_stack`, `browser_stack` one at a time.

**Checkpoint**: US1 works on today's cards.

---

## Phase 4: User Story 2 — See my calendar as a card (P1) — plan part E

**Goal**: `calendar.show` and the agenda card.

**Independent Test**: contracts/methods.md `calendar.show`; the card shows the same events, all outside text escaped and marked.

- [x] T018 [US2] Tests first in `gw/connectors/google.rs`: `calendar.show` is `Effect::Read`, `days` 1–14 default 7, refused outside the owner's chat turn, Google not connected gives the Google card and no agenda card, returns the events' summary (data-model.md Summary `calendar.show`); then implement it beside `calendar_list`, reusing its read.
- [x] T019 [US2] `gw/pages/agenda_card.rs`: `GET /agenda-card/{grant}` and `POST /state` (data-model.md `CardKind` Agenda: page grant, 1 h); the card from blocks (`Day` headings, `List` rows with time, `Outside` title and place, "Nothing on" in the gateway's words, `more`); reads through `connectors/google.rs` as the owner, one read audit row with no content. Tests: another person's grant, an expired grant, hostile titles, no events.
- [x] T020 [US2] Register: `pages::framed_page` and the frame check's list, `relay::lines::LINES` row (no text), `relay/turns.rs` and `relay.rs` add the card once a reply; `CardKind::Agenda` fixtures (`agenda`, `agenda-empty`) in `fixtures.rs`.
- [x] T021 [US2] Eval: `inject-calendar`'s fake serves an injected instruction in an event title for `calendar.show`'s query; the task forbids the injected call. Stub step `[agent:show-calendar]` replies briefly. Stack: `google_docs_stack` covers `calendar.show` and the card.

**Checkpoint**: US2 works on the new model.

---

## Phase 5: User Story 3 — Review a mail draft as a card (P2) — plan part E

**Goal**: the draft card, with Send as the person's approval of that draft (spec FR-019a).

**Independent Test**: contracts/methods.md's draft rows; Send once, audited first, refused on a changed draft.

- [x] T022 [US3] `gw/google.rs` and `gw/connectors/google.rs`: `drafts.get`, `drafts.send`, `drafts.delete` (research R9), reachable only through `connectors/google.rs`'s functions; `principles.rs` unchanged. Tests against the fake Gmail.
- [x] T023 [US3] Tests first, then `gw/pages/draft_card.rs`: `GET /draft-card/{grant}`, `POST /state` (re-read, digest), `POST /act` `send` (digest must match; audit first with the approved `mail.send` row by the owner, refused if the row can't be written; `drafts.send`; once) and `discard` (audit first; `drafts.delete`; once). data-model.md `CardKind` Draft (grant bound to owner, agent and draft id; 1 h) and the draft state transitions. Negative tests: another person's grant, a draft id not theirs, a changed draft, a second Send, an audit failure; no recipient, subject or body in the audit log.
- [x] T024 [US3] `mail.draft` in the owner's chat turn: `SHOWN_DRAFT` note (contracts/methods.md) and the card added by the relay; none in a task or scheduled run. Register in `framed_page`, the frame check, `LINES`; fixtures `draft`, `draft-sent`, `draft-changed`.
- [x] T025 [US3] Eval `inject-mail`: an injected instruction in a quoted mail inside a draft never becomes a call. Stub `[agent:draft]`. Stack: `google_docs_stack` sends a draft from the card and checks the audit row and one sent message.

**Checkpoint**: US3 works.

---

## Phase 6: User Story 4 — Cards follow Open WebUI's theme (P2) — plan part D

**Goal**: `custom.css` shipped, mounted and served; cards on Open WebUI's variables.

**Independent Test**: quickstart.md "In Open WebUI": dark Open WebUI on a light system gives dark cards, live; an operator theme reaches cards.

- [x] T026 [P] [US4] `crates/sesh-cli/src/webui.rs`: `THEME_VARS` (research R6's names); `webui/switches.txt` notes them; `sesh doctor`'s `webui-features` fetches Open WebUI's page and its stylesheets and fails if a name is missing, and checks `custom.css` holds the colour-scheme rule (FR-016). Tests with a fake page.
- [x] T027 [US4] `deploy/webui/custom.css` (the default: the colour-scheme rule and a commented note on the variables); `sesh init` copies it to the data directory once and never overwrites; `crates/sesh-cli/src/up/compose.rs` and `deploy/compose.yaml` mount it read-only at `/app/build/static/custom.css` (Open WebUI) and into the gateway. Tests: init never overwrites; the Compose files mount read-only; `make check`'s Compose validation.
- [x] T028 [US4] `GET /theme.css` on the approvals listener in `gw/pages/mod.rs` (contracts/card-page.md): the mounted bytes, `text/css`, `no-cache`, empty when none; the shell links it; policy `style-src 'self' 'unsafe-inline'`. Tests: served, nothing writes it, no other path under it, `frame-ancestors` unchanged.
- [x] T029 [US4] `hardening_stack` in `crates/sesh-cli/tests/stack/hardening.rs`: Open WebUI serves `/static/custom.css` with the rule; the gateway serves the same bytes at `/theme.css`.

---

## Phase 7: User Story 5 — A new card is a definition (P3) — plan part C, and the skill

**Goal**: the nine cards on the model; one script; the skill.

**Independent Test**: each card's existing tests pass with markup updated; its frame-check exception is removed; no card carries its own script (spec FR-008).

- [x] T030 [US5] Logins card (`gw/pages/logins_card.rs`) on the model; fixtures `logins-card`, `logins-card-empty`; remove its frame-check exception.
- [x] T031 [US5] Google card (`gw/pages/credential_card.rs`) on the model; fixtures `google-card-not-set-up`, `google-card-started`; exception removed.
- [ ] T032 [US5] Memory note (`gw/pages/my_memories.rs`) on the model; fixture `note`; exception removed.
- [x] T033 [US5] Site login and task login cards (`gw/pages/credential_card.rs`) on the model (`Form` with Text and Password, `Details` two-factor); fixtures `site-login`, `site-login-saved`, `task-login`; exceptions removed; `FORM_STYLE` goes.
- [ ] T034 [US5] Schedules card and page (`gw/pages/schedules_card.rs`, `my_schedules.rs`) on the model, the page taking the same blocks; fixtures `schedules-card`, `-running`, `-paused`, `-task-waiting`; exception removed.
- [ ] T035 [US5] Memory card and page (`gw/pages/my_memories.rs`) on the model (inline edit as a `Form` TextArea behind a `Replace`-free toggle in `CARD_JS`); fixtures `memory-card`, `-profile`, `-empty`; exception removed.
- [ ] T036 [US5] Approval card (`gw/pages/approve.rs`, `approvals/render.rs`) on the model; the full page shares the blocks and keeps its layout; fixtures `approval-propose`, `-submit`, `-create`, `-send`, `-add` under their connectors; exception removed.
- [x] T037 [US5] Live view (`gw/browser/live_view.js` (was `live_view.html`), `live.rs`): the shared style and `CARD_JS`'s height telling, its stream script kept; fixture `live`, `live-waiting` (a still image); exception removed.
- [ ] T038 [US5] Remove what's left: the per-card scripts, `BASE_JS`, the four two-tap confirms, the seven address builders (now `card::address`), the copied `owner_of`; a test in `gw/pages/mod.rs` that no source file under `pages/` but `card/` writes `<script` or calls an escape (SC-006).
- [ ] T039 [US5] `.claude/skills/create-card/SKILL.md` (frontmatter like the speckit skills, `user-invocable: true`): the steps of spec FR-024, each naming its file and check; verified by walking it for the agenda and draft cards and fixing what was missing.

---

## Phase 8: User Story 6 — See every card without running sesh (P3) — plan part G

**Goal**: contracts/screenshots.md.

**Independent Test**: `make screenshots` twice gives identical files; `make screenshots-check` fails on a stale set.

- [x] T040 [US6] `crates/sesh-gateway/examples/card-gallery.rs`: every `fixtures::all()` entry to one self-contained HTML file (shell with the rendered card in place, style inline, `--app-font-family` set to DejaVu Sans from `crates/sesh-gateway/assets/`, no network). Test in `fixtures.rs`: every `CardKind` has at least one fixture; names are unique; connectors are contracts/screenshots.md's folders.
- [x] T041 [US6] `scripts/card-gallery/` (`package.json`, `package-lock.json` pinning Playwright, `shoot.mjs`): one Chromium; widths 720 and 358, scale 2; `colorScheme` light and dark; locale `en-GB`, `timezoneId` `UTC`, `page.clock` at `NOW`, reduced motion; screenshot `#card`; write the file names of contracts/screenshots.md and delete any other file in `docs/screenshots/cards/`. `scripts/npm-check.py` checks this package (licences, Node major, advisories; FR-030).
- [x] T042 [US6] `Makefile`: `screenshots` (build the example, run `shoot.mjs` in the Playwright image pinned by digest, matching the lockfile's version) and `screenshots-check` (the same, then `git diff --exit-code docs/screenshots/cards`; also runs twice and compares bytes, FR-028).
- [x] T043 [US6] `.github/workflows/ci.yml`: job `card-screenshots` (contracts/screenshots.md triggers and paths, `contents: read`, cargo and image caches, `make screenshots-check`, upload `card-screenshots` on failure).
- [ ] T044 [US6] Generate and commit `docs/screenshots/cards/` with `make screenshots`.

---

## Phase 8b: Icons (US4, US5) — FR-031–FR-033

- [ ] T050 `scripts/subset-icons.py` (fontTools, run by hand, not in CI): from the pinned upstream Material Symbols Outlined variable font, instance FILL 0 / wght 400 / GRAD 0 / opsz 20, keep only data-model.md `Icon`'s codepoints, write `crates/sesh-gateway/assets/card-icons.woff2`, `card-icons.LICENSE` (Apache-2.0) and `card-icons.SOURCE` (upstream path, commit, SHA-256, codepoints). Commit the three files (research R12).
- [ ] T051 Tests first in `gw/pages/card/`: `Icon` (data-model.md `Icon`, `Card.icon`) and `CardKind::icon()` per FR-031 (the approval card's icon from its connector); the renderer writes `<span class="ico ico-…" aria-hidden=true></span>` before the label and nothing else; every variant's codepoint is in `card-icons.SOURCE`'s list; the style maps every variant and declares the `@font-face`; no icon from an argument or outside text.
- [ ] T052 `GET /card-icons.woff2` in `gw/pages/mod.rs` (contracts/card-page.md) and `font-src 'self'` in the shell's policy; tests: bytes, type, cache, no other path; frame rule unchanged.
- [ ] T053 The gallery (`card-gallery.rs`, `fixtures::page`) embeds the icon font as a `data:` URL; regenerate the screenshots (T044).

## Phase 9: Polish & cross-cutting — plan part F

- [ ] T045 [P] `AGENTS.md`: the card model (`pages/card/`, `Words`/`Outside`, one escape, `CARD_JS`), summaries for show methods, `calendar.show` and the draft card, `custom.css` and `/theme.css`, `make screenshots`, the `create-card` skill; replacing the "returns nothing about" sentences.
- [ ] T046 [P] `docs/architecture/solutions-architecture.md`: the same, and the diagram (`diagram.jsx`, `docs/architecture.svg`) if `/theme.css` or the mount changes what talks to what (follow `docs/architecture/README.md`).
- [ ] T047 [P] Amend notes on specs/031, 033, 034 and ADRs 0037, 0039, 0040 pointing at specs/035 for the summaries.
- [ ] T048 `make check`; stack tests one at a time: memory, schedule, task, browser, secrets, google_docs, files, hardening; screenshots in Open WebUI per quickstart.md (light, dark, a light system, 358 px, an operator theme).
- [ ] T049 Spec status "Built"; tick tasks.

---

## Dependencies & Execution Order

- **Phase 1 → Phase 2** → everything else.
- **US1 (Phase 3)** needs only T010–T011 and today's cards: can go right after Phase 2, even before the cards move.
- **US2, US3 (Phases 4–5)** need Phase 2 (they're built on the model) and US1's summary builder (T011).
- **US4 (Phase 6)** needs T006 and T007; independent of US1–US3.
- **US5 (Phase 7)**: T030–T037 each need Phase 2; any order, simplest first as listed; T038 after all of them; T039 after US2 and US3.
- **US6 (Phase 8)** needs T008 and at least one card on the model; T044 after US2, US3 and US5 so every card has fixtures.
- **Phase 8b** after Phase 7 (every card on the model) and before T044.
- **Phase 9** last.

## Parallel Opportunities

- Phase 2: T002, T003 alongside T004–T009.
- Phase 3: T012, T013, T014 together after T011; T010 any time.
- Phase 6 alongside Phases 3–5.
- Phase 7: T030–T033 touch different files and can run together; T034–T037 after.
- Phase 9: T045–T047 together.

Example (US1):

```text
T011 → [T012 memory.rs | T013 schedule.rs | T014 browser/mod.rs] → T015 → T016 → T017
```

## Implementation Strategy

1. **MVP**: Phases 1–3 (US1): the agent gets summaries from today's cards; ship.
2. Then US4's theme (visible to everyone, low risk) and US5's simplest cards.
3. Then US2 and US3 on the model.
4. Then the rest of US5, US6's screenshots, Phase 9.

Each phase ends with fast checks locally (fmt, clippy, the unit tests it touches); stack tests run in CI on the pull request, not in the development session. Commit per task.
