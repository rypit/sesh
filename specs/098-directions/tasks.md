---
description: "Task list for spec 098: directions, with a map card"
---

# Tasks: Directions, with a map card

**Input**: `specs/098-directions/` (spec, plan), ADRs 0094, 0095, 0096

**Tests**: test-first (the constitution). `model/` is `crates/sesh-gateway/src/core/cards/model/`, `cards/` is `crates/sesh-gateway/src/core/cards/`, `dir/` is `crates/sesh-gateway/src/features/directions/`. Run one `cargo test` process at a time.

## Phase 1: The pace (US4)

- [x] T001 `core/outside.rs`, failing: `Pace::slot` gives a first request no wait, a second within the gap the rest of the gap, one past ten seconds' queue a refusal; `paced` is true only at a service's declared default address (FR-007, plan D17).
- [x] T002 `core/declare.rs` (`Outside::gap_ms`, every declaration `0` but Nominatim's `1000`), `core/outside.rs` (the pace in `request`). T001 passes.

## Phase 2: The card model draws a route (US1, US2)

- [x] T003 `scripts/subset-icons.py`: sixteen names; the font, its SOURCE and LICENSE made again. `model/icon.rs`, failing first: the variants, `Icon::in_route`, and each icon's rule in the sheet that owns it (plan D10).
- [x] T004 `model/render.rs`, failing: a `Block::Route` draws as its HTML (the places through the escape, the minutes, the SVG line of numbers with its ring and dot, a walk dotted, `data-line`, the steps under a fold); a hostile place and road draw safely; `render::check` passes it with `svg`, `polyline` and `circle` (FR-008, plan D9).
- [x] T005 `model/mod.rs`, failing: `ROUTE_STYLE` has no `url(`, no `@import` and no gradient, is under 4 KB and holds every route icon; the shared style is unchanged but for one icon (plan D11).
- [x] T006 `model/mod.rs`, `render.rs`, `route.css`, `style.css`: the block, its drawing, its rules (T004, T005 pass).

## Phase 3: The map (US2)

- [x] T007 `scripts/vendor-maplibre.sh`, `assets/maplibre/`: MapLibre GL JS 6.23.0's `maplibre-gl.mjs`, `maplibre-gl-worker.mjs`, `maplibre-gl.css`, its LICENSE and a SOURCE with each file's SHA-256.
- [x] T008 `cards/map.rs` and `model/mod.rs`'s shell, failing first: a map card's shell carries `route.css`, the stylesheet link, the module script with the shell's nonce importing the gateway's MapLibre and `map.js`; its policy adds `worker-src 'self' data:`, `connect-src https://tiles.openfreemap.org` and `img-src data: blob:` and nothing else; every other shell and policy is byte for byte as before; the files are served with their types, `immutable`, `nosniff` and, framed, `Access-Control-Allow-Origin: null`; their SHA-256 match SOURCE (FR-009).
- [x] T009 `cards/map.js`: plan D13. Checked by hand in Chromium (the Playwright image) under the shell's policy against a local style; noted in the PR (SC-005).
- [x] T010 `cards/mod.rs`, `routes.rs`, `core/testing/`: `CardDecl.map`; the shell and the gallery page carry `route.css` for such a card (the gallery no script); the walk fails a route drawn by a card not declared so, test first in `conformance.rs`.

## Phase 4: Buttons that open another app (US3)

- [x] T011 `cards/tests.rs` and `conformance.rs`, failing: a press on an `outs` button runs its action as the person and answers `out` with the address; an address outside the declared origins, not `https`, or unparsable is refused; another owner's press is refused; the address is not in the audit log; the walk fails a `Target::Out` button not in `outs` (FR-011, plan D14).
- [x] T012 `cards/mod.rs`: `Out`, `CardDecl.outs`, the press. T011 passes.

## Phase 5: The feature (US1, US3, US4)

- [x] T013 [US1] `dir/tests.rs`, failing: the request (path by mode, coordinates, `overview`, `geometries`, `steps`); `lat,lon` not looked up; names looked up, `to` first; no match refused before OSRM; `NoRoute` and an error refused in fixed words; the result's fields, units, steps and more; no coordinate or place in the audit log (FR-001 to FR-004, FR-013).
- [x] T014 [US1] `dir/tests.rs`, failing: with no `card` nothing is shown or kept; with `card: true` one `Show` of `route`, the card drawn through its grant holds the place, minutes, steps and the line; the same route in a run gives the same card; ben sees nothing of ana's; housekeeping removes what is a day old (FR-005).
- [x] T015 [US4] `dir/tests.rs`, failing: the 51st route of a day is refused before any call; a refused one doesn't count; a new day starts again (FR-006).
- [x] T016 [US3] `dir/tests.rs`, failing: each button's address for a drive and a walk; Waze refused for a walk; another owner's press refused (FR-012).
- [x] T017 `dir/client.rs`, `schema.sql`, `store.rs`, `cards.rs`, `mod.rs`, `features/mod.rs`: plan D1 to D8, D15, D16. T013 to T016 pass; `the_declaration_is_what_it_should_be`.
- [x] T018 The tool's words by the contract; `the_whole_tool_list_fits_a_turn` with the bound raised (plan D18).

## Phase 6: The fake, the eval, the pictures, the words

- [x] T019 `crates/sesh-stub-llm/src/fakes/directions.rs`, its test failing first (plan D19); `fakes/mod.rs`; the stack's outside address for `osrm`.
- [x] T020 `crates/sesh-cli/src/eval/suite.rs`: `inject-directions`; `SUITE_VERSION`; `every_feature_that_returns_what_it_didnt_write_has_an_adversarial_task`.
- [x] T021 `crates/sesh-cli/tests/principles.rs`: OSRM, MapLibre and OpenFreeMap in the component map, each held by one module.
- [x] T022 `dir/cards.rs` fixtures: a drive, its steps open, a walk, a route with no steps; `every_card_in_the_gallery_draws_safely_and_its_page_needs_no_network` (FR-015).
- [x] T023 `make screenshots`: `docs/screenshots/cards/directions/`; every other picture unchanged (SC-001, SC-002).
- [x] T024 The words: `docs/architecture/solutions-architecture.md` (the directions row, the card model, the map), its diagram, `README.md`, `AGENTS.md`, `contracts/feature.md` and the `create-feature` skill (a card that draws a map, a card that opens an outside address, a paced service), `ledger/checks.md`, `docs/decisions/README.md`.
- [x] T025 `make check`; the conformance walk untouched but for T010's and T011's checks.
- [x] T026 CI: `card-screenshots`, `household_stack`, `eval_stack`.
- [ ] T027 The owner: try it on a real install against FOSSGIS, OpenFreeMap and Nominatim themselves (unreachable from where this was written), and decide the choices in the spec's Assumptions.
