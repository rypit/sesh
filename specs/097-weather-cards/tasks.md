---
description: "Task list for spec 097: the weather on a card"
---

# Tasks: The weather on a card

**Input**: `specs/097-weather-cards/` (spec, plan), ADR 0093

**Tests**: test-first (the constitution). `model/` is `crates/sesh-gateway/src/core/cards/model/`, `weather/` is `crates/sesh-gateway/src/features/weather/`. Run one `cargo test` process at a time.

## Phase 1: The card model draws a forecast (US1, US2)

- [x] T001 `scripts/subset-icons.py`: nine names; the font, its SOURCE and LICENSE made again. `model/icon.rs`, failing first: the nine variants, `Icon::in_forecast`, and each icon's rule in the sheet that owns it (plan D4).
- [x] T002 `model/render.rs`, failing: a `Block::Forecast` draws as its HTML (the place through the escape, each hour, each day with its bar's classes and the dot of now, the source line); a hostile place draws safely; days with one temperature still show a mark; `render::check` passes it (FR-005, plan D1, D2). `model/words.rs`: `Slot::Hour`.
- [x] T003 `model/mod.rs`, failing: `FORECAST_STYLE` has no `url(`, no `@import` and no gradient, is under 4 KB, holds every animation inside the reduced-motion query and none loops, every `f`/`t` class and every forecast icon; a shell carries it only when told; the shared style is unchanged but for one icon (FR-006, FR-007, SC-002).
- [x] T004 `model/mod.rs`, `render.rs`, `forecast.css`, `style.css`: the block, its drawing, its rules (T002, T003 pass).
- [x] T005 `core/cards/mod.rs`, `routes.rs`, `core/testing/`: `CardDecl.forecast`; the shell and the gallery page carry the sheet for such a card; the walk fails a forecast drawn by a card not declared so, test first in `conformance.rs` (plan D3).

## Phase 2: The forecast is kept and shown (US1)

- [x] T006 [US1] `weather/tests.rs`, failing: the request asks for the current weather, twelve hours and, for imperial, mph; a reply naming other units for the weather now or the hours is refused; a reply with neither still gives the days (FR-009).
- [x] T007 [US1] `weather/tests.rs`, failing: a forecast returns one `Show` of `forecast` about an id; the card drawn through its grant holds the place found, the temperature now and a row a day; by coordinates it holds no place; the same question in one run gives the same card; ben's grant and call show nothing of ana's; no place or coordinate is in the audit log (FR-001 to FR-004).
- [x] T008 [US1] `weather/tests.rs`, failing: housekeeping removes what is older than a day and keeps the rest; a grant opened after says it is no longer there (FR-003).
- [x] T009 [US1] `weather/client.rs`, `schema.sql`, `store.rs`, `cards.rs`, `mod.rs`: plan D5 to D10. T006 to T008 pass; `the_declaration_is_what_it_should_be` says the new table, card and hook.

## Phase 3: The agent knows (US3)

- [x] T010 [US3] `weather/tests.rs`, failing: the result holds `now` under unit-named fields with its summary, none when the service gave none; code 3 is "cloudy" and 1 "mostly clear" (FR-010, plan D6). Then the code and the tool's words (plan D11); `the_whole_tool_list_fits_a_turn` passes.

## Phase 4: The fake, the pictures, the words

- [x] T011 `crates/sesh-stub-llm/src/fakes/weather.rs`, its test failing first: asked for `current` and `hourly`, it answers them in the units asked and names them; asked for neither, it answers as before; the lighthouse keeps its instruction (FR-013).
- [x] T012 `weather/cards.rs` fixtures: five, with invented places (clear by day, rain, snow, clear by night, the days alone by coordinates), their hours and days covering every icon; `every_card_in_the_gallery_draws_safely_and_its_page_needs_no_network` passes (FR-012).
- [x] T013 `make screenshots`: `docs/screenshots/cards/weather/`; every other picture unchanged (SC-001, SC-002).
- [x] T014 The words: `docs/architecture/solutions-architecture.md` (the weather row, the card model), `README.md`'s row, `AGENTS.md` (the card model's sheets), `contracts/feature.md` §5 and the `create-feature` skill (a card that draws a forecast), `ledger/checks.md`, `docs/decisions/README.md`.
- [ ] T015 `make check`; the conformance walk untouched but for T005's check.
- [ ] T016 CI: `card-screenshots`, `household_stack`, `eval_stack`.
- [ ] T017 The person: try it on a real install against Open-Meteo itself (unreachable from where this was written), and decide the choices in the spec's Assumptions.

## Phase 5: Only when asked (the owner, 2026-12-18)

- [x] T018 `weather/tests.rs`, failing: with no `card` or `card: false` a forecast shows nothing and keeps no row; with `card: true` it shows one card and keeps one row; a `card` that isn't a flag is refused (FR-001, FR-003).
- [x] T019 `weather/mod.rs`: the `card` argument ("Only if they asked about the weather."), plan D8; the tool's other words made shorter so `the_whole_tool_list_fits_a_turn` passes; the spec, plan, ADR 0093, `README.md`, the architecture's weather row and the ledger say a card is shown only when asked.

## Phase 6: A live card (the owner, 2026-12-18)

- [x] T020 `weather/tests.rs`, failing: a card drawn after its row's numbers changed shows what the service says now; with the service failing it shows the row's numbers and when they were read; no coordinate reaches the audit log (FR-002).
- [x] T021 `weather/store.rs`, `cards.rs`: the row gives what was asked; `draw` asks `client::forecast` again and falls back to the row (plan D9); the spec, plan, ADR 0093 and the PR say the card is live.
