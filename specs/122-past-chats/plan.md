# Implementation Plan: Past chats kept in each person's folder and found through the library

**Branch**: `claude/project-thread-on9aih` | **Date**: 2026-12-25 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/122-past-chats/spec.md`, with the owner's answer of 2026-12-25 (its Clarifications)

## Summary

On main after specs 119 and 120, Open WebUI keeps every chat and sesh
keeps none: an agent sees the chat it is in and nothing of an earlier
one, and a detail it did not save to memory is out of reach.

This plan:

- has the turn build **what was said** (`Said`) at its close, for a
  chat turn with a stored chat id that ended with a reply: the cleaned
  request's messages, markers for each removed card or file, and the
  checked reply as the person saw it (research R1);
- gives it to the one feature that declares `Keeps::chats`, in its
  after-turn hook (`TurnEnded::said`), and to no other (R2);
- adds the feature `past_chats`, which owns the place `chats/`: each chat a
  directory named by its day and id, its messages in numbered parts of
  20, a turn rewriting only the parts that changed (R3, R4); two index
  kinds, `chat` and `chat-post`, in the group `chats`; one tool,
  `past_chats.read`, that reads around a hit (R6); an hourly check that
  removes the chats Open WebUI no longer holds (R7); and a `changed`
  function for hand edits (R8);
- has the core record what it posts for a run (a digest, no text), so
  a post that Open WebUI later sends back is kept as sesh's post of a
  run (R5);
- adds the core's handle `cx.chats()` (which of the owner's chats Open
  WebUI still holds) through the existing seam to Open WebUI, and a
  folder origin "deleted in the chat app" (R7);
- names the two new kinds in the library's words;
- moves each day's note into year and month folders,
  `memory/daily-notes/<yyyy>/<mm>/<yyyy-mm-dd>.md`, in the memory
  feature's one function that builds a note's path, with the day read
  from the note's name (R10).

Before a turn and memory's recall stay memory lines only (FR-014). A
background run is given no conversation (FR-015).

Tests come first at each interface: the turn's `Said` and who gets it
through the core's test kit; the feature's directory, parts, items,
read and check through the kernel with the fake Open WebUI; the
library over a folder with chats; isolation negatives for each; the
conformance walk untouched.

## Technical Context

**Language/Version**: Rust (stable, pinned), `#![forbid(unsafe_code)]`, in the core and one new feature; no change to the runtime.

**Primary Dependencies**: none new. The folder store (`core/folders/`), the index (`core/index/`), the hooks (`core/hooks.rs`), the turn (`core/runs/turn/`), the post (`core/runs/post.rs`) and the seam to Open WebUI (`core/seams/webui.rs`) as they are.

**Storage**: the person's folder (`chats/`), two new owner tables (`chats_kept` for the feature, `posted` for the core), new values in `index_items.kind`. No migration (ADR 0043 d30).

**Testing**: `cargo test -p sesh-gateway-core` (turn `Said`, hooks, posted, `cx.chats()`, origin), `-p sesh-feature-past-chats` (new), `-p sesh-feature-library`, `-p sesh-feature-memory` (before-turn unchanged), `-p sesh-features` (conformance, tool list in a turn), `-p sesh-cli --test principles --test specs`; `make check`. Stack groups in CI as they run today; `household_stack` gains a past-chat check.

**Target Platform**: the gateway in its container.

**Project Type**: one service's core and one new feature, plus the library's words.

**Performance Goals**: keeping a chat writes at most the changed parts (usually one) and their items, within a tenth of a second for a ten-message chat (SC-006); a search over a heavy year's chats within half a second more than memory alone (SC-005); the deletion check reads Open WebUI's lists a page at a time and one chat only for an id missing from both lists.

**Constraints**: no word, chat id or query in the audit log, a log or a status (FR-022); nothing added before a turn (SC-003); no feature names another; the core names no feature; the tool list still fits a turn with one more tool.

**Scale/Scope**: a household; a heavy year is 1,000 chats and 20,000 messages a person. Touched: `core/relay/mod.rs` (keep each removed card's kind and file's name for `Said`), `core/runs/turn/mod.rs` (keep the checked reply, build `Said`), `core/runs/turn/said.rs` (new), `core/declare.rs` (`Keeps::chats`, `TurnEnded::said`), `core/hooks.rs` (give `said` to the one feature), `core/runs/post.rs` and a core schema step (`posted`), `core/chats.rs` (new: `cx.chats()`), `core/cx.rs` (the handle), `core/seams/webui.rs` and its fake (list ids, archived ids), `core/refs.rs` (the shelf trait's new call), `core/folders/changes.rs` (`Origin::ChatApp`), `core/testing/conformance.rs` (at most one `Keeps::chats`); `crates/features/past_chats/` (new); `crates/sesh-features` (list it); `features/library/src/lib.rs` (words); `crates/sesh-stub-llm/src/fakes/past_chats.rs` and its scripted conversations; `features/memory/src/store.rs` and `cards.rs` (a note's path and day, the recent notes), the stub's note fixture (`crates/sesh-stub-llm/src/main.rs`) and the stack tests that name a note's path (`crates/sesh-cli/tests/stack/household.rs`, `lifecycle.rs`); `crates/sesh-cli/src/eval/suite.rs` (two tasks); `crates/sesh-cli/tests/principles.rs` if a component map line changes (none expected); `docs/architecture/solutions-architecture.md`; `README.md` and `AGENTS.md` (the feature list); the ADR.

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1.*

- **I. The control plane is the only trusted zone**: the gateway alone
  builds `Said` from the request the relay cleaned and the reply the
  turn checked, and the gateway alone writes `chats/`. Nothing an agent
  or a page says decides what is kept: the turn's code does, by role
  and part type. PASS.
- **II. One way out**: one new tool (`past_chats.read`), through the
  gateway, reading only the caller's owner's chats. The deletion check
  reaches Open WebUI through the existing seam with the existing key,
  on routes that key already reaches (`/api/v1/chats`). No new listener
  or outside service. PASS.
- **III. Agents never see secrets**: a card's address (which carries a
  grant) is already removed by the relay; a kept chat holds a card's
  kind only. The person's key stays in the core. PASS.
- **IV. Per-user isolation**: the folder is the owner's; `chats_kept`
  and `posted` are owner tables under forced row-level security; index
  items carry the owner; `cx.chats()` asks only as the transaction's
  owner. Negative tests: another person's chat is never kept in this
  folder, found, read around or checked; `past_chats.read` with another
  owner's chat id is refused (FR-020). PASS.
- **V. Side effects need approval**: keeping and removing a chat are
  the gateway's own record, inside sesh, like a run's log line; nothing
  is sent, bought or changed outside sesh, and nothing in Open WebUI is
  changed. `past_chats.read` reads. PASS.
- **VI. Agent-authored content never becomes trusted implicitly**: what
  was said, by the person or the agent, and a post's words, are data:
  kept as text, found under kinds that say who said it, returned as
  data (FR-021); the adversarial eval `inject-chat` checks it. Nothing
  kept widens what any agent can do. PASS.
- **VII. Local-first**: the chats are on the home server's volume, as
  Open WebUI's copy already is. PASS.
- **VIII. Adopt before build**: nothing adopted; Open WebUI stays the
  one module's component (`core/seams/webui.rs`); the feature is
  glue over the folder and the index. PASS.
- **IX. Swappable inference**: untouched; passages are embedded by the
  same alias. PASS.
- **X. Every guarantee is executable**: each FR has a test (tasks.md),
  with a negative test for each isolation rule; the conformance walk
  gains the check that at most one feature declares `Keeps::chats`; no
  check is weakened. PASS.
- **XI. sesh knows what it did**: a change to the folder is recorded
  before the disk and settled after, as every folder change is; no
  change reaches outside sesh. PASS.

**ADR**: required. The gateway starts keeping conversations, which it
has never done (threat model: what a copy of the gateway's volume or a
backup holds), and the core gives one feature the turn's words and a
new way to ask Open WebUI about the person's chats (a component
boundary and what talks to what). ADR 0114, "sesh keeps each chat's
words in the person's folder", is written in its task (tasks.md) and
names this spec.

## Project Structure

### Documentation (this feature)

```text
specs/122-past-chats/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── said.md       # what the turn gives the past_chats feature
│   └── chats.md      # the feature: place, kinds, tool, check
├── checklists/
└── tasks.md
```

### Source Code (repository root)

```text
crates/sesh-gateway-core/src/
├── runs/turn/said.rs      # new: Said from the cleaned body and reply
├── runs/turn/mod.rs       # keep the checked reply; build Said at close
├── declare.rs             # Keeps::chats; TurnEnded::said
├── hooks.rs               # said only to the Keeps::chats feature
├── runs/post.rs           # record a post's digest in `posted`
├── chats.rs               # new: cx.chats(): which ids Open WebUI holds
├── cx.rs                  # the handle
├── refs.rs                # Shelf: chat_ids, archived_chat_ids, chat_gone
├── seams/webui.rs         # the lists, paged; one chat's gone or not
├── seams/webui/fake.rs    # the fake's lists and archived chats
├── folders/changes.rs     # Origin::ChatApp
├── schema/                # `posted` (core step)
└── testing/conformance.rs # at most one Keeps::chats
crates/features/past_chats/
├── Cargo.toml
└── src/
    ├── lib.rs             # the declaration
    ├── keep.rs            # after a turn: parts, row, items
    ├── parts.rs           # a chat's parts: write and read
    ├── read.rs            # past_chats.read
    ├── check.rs           # hourly: chats Open WebUI no longer holds
    ├── changed.rs         # hand edits
    ├── schema.sql         # chats_kept
    ├── seed.rs            # the conformance seed (testing)
    └── tests.rs
crates/features/library/src/lib.rs   # words for chat and chat-post
crates/features/memory/src/store.rs  # a note's path by year and month; its day from its name
crates/features/memory/src/cards.rs  # recent notes across month folders
crates/sesh-features/                # list past_chats
crates/sesh-stub-llm/src/fakes/past_chats.rs
crates/sesh-cli/src/eval/suite.rs    # past-chat, inject-chat
docs/decisions/0114-sesh-keeps-each-chats-words-in-the-persons-folder.md
```

**Structure Decision**: one new feature owns `chats/`, as each feature
owns its place (ADR 0113 d3); the core gives it the turn's words and
the one question to Open WebUI it needs, naming no feature (R2, R7).

## Complexity Tracking

None. A new feature is the smallest owner for a new place in the
folder; the core's additions are one input to an existing hook, one
handle and one table.
