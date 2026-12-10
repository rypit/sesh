---
description: "Task list for spec 047: a shorter tool list, as easy to find a tool in"
---

# Tasks: A shorter tool list, as easy to find a tool in

**Input**: `specs/047-shorter-tool-list/` (spec, plan, contracts/tool-words.md), ADR 0048

**Tests**: test-first (the constitution). `gw/` is `crates/sesh-gateway/src/`. Run one `cargo test` process at a time; `make test-db` first.

## Phase 1: The measure before

- [x] T001 Record what the list weighs before any change: `cargo test --locked -p sesh-gateway --lib the_whole_tool_list_fits_a_turn -- --nocapture` (85 tools, 47,788 bytes on 2026-12-10). For SC-004, the person runs `sesh eval` on this commit against a real model and keeps the run.

## Phase 2: User Story 1 - The same tools, listed in fewer bytes (P1)

**Independent Test**: `cargo test --locked -p sesh-gateway --lib core::input`, then `core::agents`, then `core::kernel`.

- [x] T002 [US1] `gw/core/input.rs` tests: `listed` leaves out `minLength`, `maxLength` and `maxItems` at every depth (an argument, a list's items, a list of lists, a `Cell`), keeps `type`, `description`, `required`, `enum`, `minimum`, `maximum` and `items`, and keeps an argument that is itself named `maxLength` (FR-001; plan D2, D3). Failing: there is no `listed`.
- [x] T003 [US1] `gw/core/agents/tests.rs`: over `features::REGISTRY`, each listed tool against its action's full schema: the same arguments, types, descriptions, `required`, `enum`, `minimum` and `maximum`; no listed schema holds `minLength`, `maxLength` or `maxItems` as a keyword (FR-001, FR-013; ADR 0048 d4, d8). And the executor's descriptors (`offered`) still hold the full schema (FR-005). Failing.
- [x] T004 [US1] `gw/core/input.rs`: `listed(schema)`; `gw/core/agents/mod.rs`: `tools()` lists with it and nothing else calls it (FR-001, FR-002, FR-005; plan D1). T002 and T003 pass; the size test prints about 42,245 bytes (SC-001's 42,500).
- [x] T005 [US1] `gw/core/input.rs` and `gw/core/kernel/tests.rs`: failing tests that a text too short or too long and a list too long are refused naming the argument and the bound ("input.query is too long: at most 5 characters"), with no value of the argument, and that the audit row's reason is still the fixed word (FR-003, FR-004; plan D5).
- [x] T006 [US1] `gw/core/input.rs`: `Problem` carries the bound it broke and its unit; `Display` says it; `what` is unchanged (FR-004). Search `crates/` for tests that pin the old words of a refusal and fix those that pin the caller's message (plan D11).

## Phase 3: User Story 2 - Each thing is said once (P2)

**Independent Test**: `cargo test --locked -p sesh-gateway --lib core::agents`, then each feature's tests after its edit.

- [x] T007 [US2] `gw/core/agents/tests.rs`: over `features::REGISTRY`, no asking action's `about` holds one of the contract's asked-first sentences (FR-006, FR-013; plan D7). Failing: 29 tools.

For each task below: edit the feature's `about` in `mod.rs` and its arguments' doc comments in `actions.rs` by `contracts/tool-words.md` (FR-006 to FR-010); change no tool's name and no first sentence's meaning; first search the feature's tests, its fake (`crates/sesh-stub-llm/src/fakes/`), its eval task and `docs/` for any sentence about to change (plan D11); then run that feature's tests.

- [x] T008 [P] [US2] `gw/features/memory/`: `recall`'s description stops repeating `beyond_profile`; read whether "up to 500 characters" is the handler's limit or should be the type's (plan, not known yet; contract rule 10).
- [x] T009 [P] [US2] `gw/features/{library,web,wiki,weather,places}/`: `library_search`'s description stops repeating `kind` and `in`; `query` loses its comment on `web` and `wiki`; defaults on their arguments only.
- [x] T010 [P] [US2] `gw/features/news/`: `add` loses its asked-first sentence and stops repeating `name`; `latest` stops repeating `since` and its default.
- [x] T011 [P] [US2] `gw/features/docs/`: `query` and `title` lose their comments; the default on `limit` only.
- [x] T012 [P] [US2] `gw/features/files/`: `make`'s description says what it makes, the two kinds of file and what comes back, and the shape of a PDF's parts and a sheet's rows is said once, in its arguments; `read`'s `id`, `write`'s `text` and `make`'s `title` lose their comments.
- [x] T013 [P] [US2] `gw/features/browser/`: `upload`'s and `submit`'s asked-first sentences ("Always asks your owner first." goes; "runs only if the page still shows that button" stays); a snapshot is explained on `open` and named on the others.
- [x] T014 [P] [US2] `gw/features/{schedule,goal}/`: `schedule_propose`'s description says what a schedule is and what the person chooses, and how it runs is said once, in `at`, `days`, `every_minutes`, `watch` and `ends`; `cancel` loses its asked-first sentence.
- [x] T015 [P] [US2] `gw/features/google_calendar/`: the asked-first sentences; `calendar` and `zone` explained on `events` and shorter on the others; `title` loses its comment on `add` and `change`; the default on `limit` only.
- [x] T016 [P] [US2] `gw/features/google_docs/`: the asked-first sentences; `find`'s description stops repeating `kind`; an `id` explained on `read`; the defaults on `limit` only; `create`'s `title` loses its comment.
- [x] T017 [P] [US2] `gw/features/google_mail/`: the asked-first sentences, but `send` keeps "unless they allowed all its recipients before" and `draft` keeps "Nobody is asked." (plan D7); a thread's `id` loses its comment on `archive`, `label`, `thread` and `trash`.
- [x] T018 [P] [US2] `gw/features/google_contacts/`: the asked-first sentences; a contact's `id` loses its comment on `change`, `get` and `remove`.
- [x] T019 [P] [US2] `gw/features/google_sheets/`: the asked-first sentences; a spreadsheet's `id` explained on `get` only; a range's format explained on `read` and named on `clear`; `add_tab`'s `name` loses its comment.
- [x] T020 [P] [US2] `gw/features/google_slides/`: the asked-first sentences; a presentation's `id` explained on `get` only; a slide's `id` on `read` only.
- [x] T021 [US2] T007 passes. Read the whole list once as an agent is listed it, tool by tool, against the contract (rules 1 to 5 and 7 to 11), and against the list before (T001): 85 tools, the same names, each first sentence the same in meaning (FR-010, SC-002).

## Phase 4: The bound, the guides, and the proof

- [x] T022 `gw/core/agents/mod.rs`: `MAX_TOOL_LIST_BYTES` is 40 KiB and its comment says what the list measures and why the bound fell (FR-012, SC-001).
- [x] T023 [P] `gw/core/input.rs`'s module comment, `specs/037-features-and-core/contracts/feature.md` section 3 and `.claude/skills/create-feature/SKILL.md` step 3 say what an agent is listed of an action's arguments: the schema without text and list bounds, the full one checked (FR-011; ADR 0048 consequences). `docs/architecture/solutions-architecture.md` where it says what a tool's schema is, if it does. ADR 0048's status, on the person's word.
- [ ] T024 `make check`; `eval_stack` and `household_stack` once each locally; the stack groups in CI (SC-003).
- [ ] T025 [US3] The person runs `sesh eval` on the change, the same model and the same way as T001, then `sesh eval compare`: no task that passed before fails (SC-004). A task that now fails names the tool whose words are looked at again.

## Dependencies

- T002, T003 before T004; T005 before T006. T004 and T006 are independent of each other.
- T007 before T008 to T020, which are independent of each other (different folders) and of Phase 2.
- T022 after T004 and T021: the bound is lowered once the list is measured.
- User Story 1 alone (T002 to T006) is a whole change: 5,536 bytes less, no feature touched.

## What was measured (2026-12-10)

| After | Bytes |
| --- | --- |
| Before | 47,788 |
| The listed schema (T004) | 42,245 |
| Asked-first sentences, doubled defaults, restating comments (T007 to T020, by rule) | 40,324 |
| Descriptions that repeated their arguments (T008 to T020, by hand) | 38,284 |

- T008: `memory_remember`'s "up to 500 characters" is the feature's
  own setting (default 500), checked by the handler; the type's 2,000
  is the most the setting may be. Left as it is.
- T023: done; ADR 0048 is Accepted, on the person's word, once the
  change merged. `docs/architecture/solutions-architecture.md` says
  nothing of a tool's schema.
- T024: `cargo fmt`, clippy, every workspace test, the npm check, the
  diagram check, Compose validation and the guards pass. `cargo deny`
  is not installed in the session, and no stack group was run: both
  are CI's.
