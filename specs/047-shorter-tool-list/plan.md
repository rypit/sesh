# Implementation Plan: A shorter tool list, as easy to find a tool in

**Branch**: `claude/clever-carson-gkwzpp` | **Date**: 2026-12-10 | **Spec**: [spec.md](spec.md) | **Contract**: [contracts/tool-words.md](contracts/tool-words.md) | **ADR**: [0048](../../docs/decisions/0048-a-listed-schema-without-text-and-list-bounds.md)

## Summary

Two changes to the core, then words in each feature, test-first:

1. **The listed schema** (FR-001 to FR-003, FR-005). A test over the
   registry compares each listed tool with its action's full schema
   and fails on a text or list bound. Then `core/input.rs` gains
   `listed(schema)`, which leaves out `minLength`, `maxLength` and
   `maxItems` at every depth, and `agents::tools()` lists with it.
   Nothing else calls it.
2. **A refusal names its bound** (FR-004). `input::Problem` carries
   the bound it broke; what the caller is told gains ": at most 2000
   characters"; the audit log's reason stays the fixed word.
3. **The words** (FR-006 to FR-010). A test over the registry fails
   on an asked-first sentence in an asking action's `about`. Then
   each feature's `mod.rs` and `actions.rs` are edited by the
   contract, one feature a task, its own tests run after each.
4. **The bound** (FR-012): `MAX_TOOL_LIST_BYTES` to 40 KiB, its
   comment saying what the list measures.
5. **The guides** (FR-011): the sentence in the feature guide and the
   `create-feature` skill that says what an agent is shown of an
   action's arguments; `core/input.rs`'s own module comment.
6. **The proof** (SC-004): the eval before and after, compared.

Steps 1 and 2 touch no feature. Step 3 touches no core code.

## Technical Context

**Language/Version**: Rust (workspace edition, toolchain pinned)

**Primary Dependencies**: none new

**Storage**: none

**Testing**: `make check`; `eval_stack` and `household_stack` once locally; the stack groups in CI; `sesh eval` against a real model, by the person

**Target Platform**: the Compose stack

**Project Type**: the gateway

**Constraints**: the core names no feature (the checks walk `features::REGISTRY`, as `the_whole_tool_list_fits_a_turn` does); one type per action, no second schema; the audit log keeps no argument; a tool's name and its first sentence's meaning do not change

**Scale/Scope**: `core/input.rs`, `core/agents/mod.rs` and their tests; `about` and doc comments in the 18 features (85 tools); two guides

## Decisions

- **D1. The cut is in `tools()`, not in `offered()`.**
  `Surface::offered` builds the descriptors both the tool list and
  the executor's stubs are made from (`executor/src/host.js` hands
  `m.input` to the Code Mode runtime as each stub's schema), and
  `core/commands.rs` and `core/cards/` read `a.run.input()`
  themselves. Cutting in `tools()` reaches the list and nothing
  else, which is FR-005. *Instead of*: cutting in `offered()`, which
  would change what the executor is given.
- **D2. `listed` lives in `core/input.rs`**, beside `subset`, which
  already says which keywords a schema may hold: the two lists of
  keywords stay in one file. It walks a schema as `check` does
  (`properties`, then `items`), so an argument that happens to be
  named `maxLength` is an argument, not a keyword.
- **D3. Every depth.** `files_make` nests two levels of lists and a
  `Cell` carries `maxLength: 32767` on each; the saving is there as
  much as on the top level.
- **D4. Number ranges stay** (ADR 0048 d6).
- **D5. The refusal's number comes from the schema being checked.**
  `Problem { at, what }` gains the bound and its unit (characters,
  items); `Display` writes "`at` `what`: at most N characters" (or
  "at least N"). `stop(400, p.to_string(), p.what)` in the kernel is
  unchanged, so the caller gets the number and the audit row the
  fixed word. The same words reach the operator's command and a
  script's call: one refusal, every surface.
- **D6. Both checks are unit tests over the registry in
  `core/agents/tests.rs`**, beside the size test, not rows of the
  conformance walk: they are about the list an agent is given, and
  the walk is about what each action does from each surface.
- **D7. The asked-first sentences are a fixed list in the test**,
  the contract's three. A sentence that says more ("unless they
  allowed all its recipients before") is not on it and stays.
  `google_mail_draft`'s "Nobody is asked." stays: it is on an action
  that never asks, and tells a model how a draft differs from a
  send.
- **D8. A default is said on its argument** (contract rule 4), so
  eight descriptions lose "(N unless limit says)" and the twelve
  `limit` arguments keep their comment. The spec's count of
  restatements (32) already leaves them out.
- **D9. The bound is lowered last**, once the list is measured after
  the words. After step 1 alone the list is expected at 42,245 bytes
  (SC-001's 42,500); the test prints what it measures at each step.
- **D10. The runtime is not changed.** It counts the tools it is
  given (`runtime/src/agent.js`), so a shorter list is more room
  with no change there.
- **D11. Words pinned elsewhere are found, not assumed.** Before a
  feature's words change: search its tests, its fake, its eval task
  and `docs/` for the sentence. `specs/038`'s data model and older
  specs are history and are not edited.

## Constitution Check

*Passes; no amendment. ADR 0048 records the one rule that changes.*

| Principle | |
| --- | --- |
| I. The control plane is the only trusted zone | Complies: the change is in the gateway; what the kernel checks is unchanged. |
| II. One way out | Complies: no route changes. |
| III. Agents never see secrets | Complies: a refusal's number is the type's bound, never a value. |
| IV. Per-user isolation | Complies: nothing about owners changes. |
| V. Side effects need approval | Complies: no gate changes; that a tool may ask is still said, once, by the core. |
| VI. Agent-authored content never becomes trusted | Complies: every word listed is fixed text of the code, as now. |
| VII. Local-first | Not touched. |
| VIII. Adopt before build | Complies: no component, no new module reaching one. |
| IX. Swappable inference | Served: a shorter list fits a smaller window. |
| X. Every guarantee is executable | Complies: no check is weakened. The kernel's argument checks are untouched; two checks are added (D6). |

## Project Structure

```text
specs/047-shorter-tool-list/
├── spec.md, plan.md, tasks.md
├── contracts/tool-words.md
└── checklists/requirements.md
docs/decisions/0048-a-listed-schema-without-text-and-list-bounds.md

crates/sesh-gateway/src/core/
├── input.rs            # listed(); Problem carries its bound; the module comment
├── agents/mod.rs       # tools() lists with listed(); MAX_TOOL_LIST_BYTES = 40 KiB
├── agents/tests.rs     # listed against full, tool by tool; no bound listed;
│                       # no asked-first sentence; the size
└── kernel/tests.rs     # a too-long text's refusal says the bound; its audit row does not
crates/sesh-gateway/src/features/<each>/{mod.rs,actions.rs}   # words only
specs/037-features-and-core/contracts/feature.md              # section 3
.claude/skills/create-feature/SKILL.md                        # step 3
```

No `research.md`, `data-model.md` or `quickstart.md`: nothing is
stored, no interface is added, and the decisions above are the
research. How to see it work:

```sh
make test-db
cargo test --locked -p sesh-gateway --lib core::input
cargo test --locked -p sesh-gateway --lib the_whole_tool_list_fits_a_turn -- --nocapture   # prints the size
make check
```

and, by the person, on a real model: `sesh eval` on the commit before
and on the change, the same way of running, then `sesh eval compare`.

## What is not known yet

- **What a real model does with the shorter list** (SC-004). No
  session can show it; the eval run is the person's.
- **What the hand edits save.** Estimated at 2,000 to 3,000 bytes.
  The measured cuts reach 40,284 bytes, 676 under the new bound, so
  the bound holds either way, with little room if the estimate is
  high.
- **Whether `memory_remember`'s "up to 500 characters" is the
  handler's own limit** or a mismatch with its type's 2,000. Read
  when `memory`'s words are edited; contract rule 10 says the words
  give the bound the type declares.
