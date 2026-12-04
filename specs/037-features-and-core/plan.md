# Implementation Plan: Features and a core

**Branch**: `claude/zealous-pascal-qk9t80` | **Date**: 2026-12-04 | **Spec**: [spec.md](spec.md) | **ADR**: 0043 (Proposed)

## Summary

The gateway's code becomes two parts: a core (the kernel, the
scheduler, the chat relay, the ports, the shared seams) and features
(one folder and one declaration each). The work is a long move with no
change in behaviour, so it lands behind a guard: a layer test that
lists today's violations and only lets the list shrink.

Seven parts, in this order. Only **A** is planned to the file level.

- **A** the vocabulary, the folder layout and the layer test. No code
  moves.
- **B** the kernel's entry point for actions, with the agent's call
  path on it. No feature moves.
- **C** memory moves, as the proof of the shape: one folder, one
  declaration, its three surfaces on one handler each, its hooks.
- **D** the hooks, each replacing its private routes.
- **E** the scheduler becomes the core's; `schedule` and `task` hand it
  work.
- **F** the other features move, one per pull request.
- **G** `search` and `geo` become four features.

The open questions in [spec.md](spec.md) are decided before the part
that needs them: 1 and 2 before C, 3 and 4 before D, the names before
G.

## Technical Context

**Language/Version**: Rust (workspace edition, `#![forbid(unsafe_code)]`)

**Primary Dependencies**: none new in part A. A connection pool is a candidate for open question 1 and needs its own justification there.

**Storage**: no schema step in part A. Later parts move tables between modules, not between databases; any schema change bumps `sesh_core::SCHEMA_VERSION` as usual.

**Testing**: `make check` for every part; the stack tests one at a time for each moved feature (`memory_stack` for part C); CI is the final check.

**Constraints**: no behaviour change except the tool names of part G; one feature per pull request; the gateway stays one crate until its modules are acyclic.

## Constitution Check

*Passes. No principle changes.*

- **I (the control plane is the only trusted zone)**: unchanged. Features run in the trusted plane, in Rust; the kernel is where authority is exercised.
- **II (one way out)**: unchanged. Tools stay exactly what the Code Mode MCP exposes; outbound requests become the kernel's.
- **III (agents never see secrets)**: strengthened. Only the kernel reads the secret store; a feature gets a narrowed handle.
- **IV (per-user isolation)**: strengthened. The kernel derives the owner for every action from every surface, not only for agent calls.
- **V (side effects need approval)**: unchanged for agents. The person's own action on a card needs no approval, as on today's cards and pages; it is always audited first.
- **VI (agent content never trusted)**: unchanged. A before-a-turn hook's text is untrusted by contract; effects are never authored by the agent.
- **VII (local-first)**: unchanged. No new outside reach; part G renames the reach to four services that exist today.
- **VIII (adopt before build)**: unchanged rule, new placement. Still one module per component; the component map's entry for SearXNG, Kiwix, Open-Meteo and Nominatim becomes four.
- **IX (swappable inference)**: unchanged. The model channel stays the gateway's only way to a model, and becomes the kernel's.
- **X (every guarantee is executable)**: the layer test is added first. Every check that names a module follows it when it moves; none is removed.

The constitution's wording ("every feature goes through specify…",
"`specs/NNN-feature/`") changes to "spec" as a PATCH amendment, in the
change that makes FR-002's wording change. Not in part A.

## Project Structure

### Documentation (this spec)

```text
specs/037-features-and-core/
├── spec.md
├── plan.md          # this file
├── vocabulary.md    # the terms, one example each
└── tasks.md
```

### Source Code

The target, under `crates/sesh-gateway/src/`. Part A creates only the
two folders' `mod.rs` and the test's map; nothing else moves in it.
Names below the two top folders are proposed.

```text
core/
├── kernel/      # actions, actors, the gate, audit, approvals, rules,
│                # secrets, outbound requests, the model channel,
│                # effects and notices, the hook list
├── scheduler/   # starts runs and pieces, records their steps
├── relay/       # a person's message: turns, the reply, its cards
├── ports/       # the addresses the gateway listens on
└── seams/       # Postgres, Infisical, ntfy, the model router,
                 # Open WebUI, the executor
features/
├── mod.rs       # the registry: one line a feature
├── memory/      # first to move
├── files/
├── docs/        # with its seam to Paperless
├── feeds/       # with its seam to Miniflux
├── browser/     # with its seam to the browser (CDP)
├── schedule/
├── task/
├── web/ wiki/ weather/ places/   # names open; a seam each
└── testgate/    # test stacks only
```

Where today's modules go:

| Today | Goes to |
| --- | --- |
| `calls.rs`, `audit.rs`, `approvals/`, `policy.rs`, `secrets.rs`, `owners.rs`, `capability.rs`, `limits.rs`, `redact.rs`, `model.rs`, `notify.rs` | the kernel, or a core seam where it reaches a component |
| `schedule::scheduler`, `schedule/run.rs`, `Gateway.runs`, the step half of `task/` | the scheduler |
| `relay.rs`, `relay/` | the relay, without what it knows of memory, files, tasks and the browser |
| `listen.rs`, `auth.rs`, `mcp.rs`, `main.rs`'s listeners, the page and card shells in `pages/` | ports |
| `db.rs`, `webui_chats.rs`, `executor.rs` | core seams |
| `connectors/memory.rs`, `pages/memory.rs`, `pages/my_memories.rs` | `features/memory/` |
| `connectors/files.rs`, `files/`, `pages/files.rs` | `features/files/` |
| `connectors/docs.rs`, `connectors/feeds.rs`, `pages/feeds.rs` | `features/docs/`, `features/feeds/` |
| `browser/`, `pages/logins_card.rs`, `pages/credential_card.rs` | `features/browser/` |
| `connectors/schedule.rs`, the rest of `schedule/`, `pages/schedules*.rs`, `pages/my_schedules.rs` | `features/schedule/` |
| `connectors/task.rs`, the rest of `task/`, `pages/tasks.rs` | `features/task/` |
| `connectors/search.rs`, `connectors/geo.rs`, the `Upstream` in `connectors/mod.rs` | the four of part G |

**Not placed by the agreed model**, to settle before the part that
meets them:

- `index/` and `connectors/library.rs`. Memory, files and
  `library.search` all use the index; the model names neither a
  "library" feature's ownership of it nor an index handle.
- `refs.rs` and `connectors::file_bytes`. A file reference crosses
  features today (a download from the browser, a document, one of the
  person's files), and `file_bytes` names each source.
- The card model, `pages/card/`. ADR 0041 keeps it one model; this plan
  assumes it is the core's, drawn for every feature.
- The commands' code. The surface is the `sesh` CLI, a separate crate
  (`crates/sesh-cli/src/memory.rs` and its like), so a feature's
  command lives outside the feature's folder unless the declaration
  generates it. This bears on FR-008.
- The closed lists that name features today: `sesh_core::CONNECTOR_NAMES`,
  `CONFIRMS`, `APPROVAL_DISPLAY`, `approvals::render::WORDS`,
  `relay::lines::LINES`, `pages::framed_page`, `index/kinds.rs`,
  `up::STEPS`. Each becomes part of a declaration or stays a core list
  with a completeness test; FR-008 needs the first.

## The layer test (part A)

In `crates/sesh-cli/tests/principles.rs`, beside the component map and
reusing its `sources("sesh-gateway")`:

- **`PARTS`**: a map from each source path (a file, or a folder with a
  trailing `/`) to `Core` or `Feature(name)`, and for each feature the
  module paths that name it (`crate::connectors::memory`,
  `connectors::memory::`, `crate::task::`, …).
- **`KNOWN`**: today's violations, each `(file, feature named)`.
- **Tests**:
  - `every_gateway_file_is_core_or_one_feature`: a file in no part
    fails.
  - `the_core_names_no_feature_and_no_feature_names_another`: a
    violation not in `KNOWN` fails, naming file and feature. The
    registry file is the one exception.
  - `the_known_violations_only_shrink`: an entry of `KNOWN` that no
    longer occurs fails, and `KNOWN.len()` may not exceed a constant
    that is only ever lowered.
  - `a_new_violation_fails`: the check run on a made-up source, as
    `a_second_module_reaching_a_component_fails` does today.

The test reads source text, as the rest of `principles.rs` does. It
finds a name, not a dependency through a type; that is enough to hold
the line until the modules can be split into crates, where the compiler
takes over.

## Complexity Tracking

None in part A. Two things to justify later, each in the part that
adds it: a connection pool (open question 1), and both shapes existing
side by side between parts B and G.
