---
description: "Task list for spec 101: every card fits one phone screen"
---

# Tasks: Every card fits one phone screen

**Input**: `specs/101-cards-fit-a-phone/` (spec, plan)

**Tests**: test-first (the constitution). `model/` is `crates/sesh-gateway/src/core/cards/model/`.

- [x] T001 `model/mod.rs`, failing: `every_card_fits_one_phone_screen` fails, naming the gallery's phone pictures taller than `PHONE_HEIGHT` (FR-001).
- [x] T002 `model/render.rs`, failing first: the expiry on the top line and not under the buttons; a long quote's box is `quote long`; `Block::Scroll` draws its box; `model/mod.rs`: the decision's style (FR-003, FR-004).
- [x] T003 `model/style.css`, `render.rs`, `words.rs`, `mod.rs`: facts beside their labels, buttons side by side, the boxes, the spacing; `forecast.css`, `route.css`.
- [x] T004 `core/cards/connect.rs`, `core/seams/oauth.rs`: making the client folded; the notes; `googles_steps_end_at_the_cards_own_form` unchanged.
- [x] T005 `features/job/`, `features/memory/cards.rs`, `features/google_mail/mod.rs`: the cards' own changes.
- [x] T006 `make screenshots`: T001 passes.
- [x] T007 `make check`.
- [x] T010 `features/job/tests.rs`, `model/render.rs`, failing first: the recipe's name suggested from the request; a finished step folded under its title, and not counted toward the box (FR-006, FR-007). Then `features/job/cards.rs` (`suggested`), `render.rs` (`track`), `style.css`.
- [ ] T008 CI: every check, `card-screenshots` included.
- [ ] T009 The owner: the pictures, and the choices in the spec's Clarifications.
