# Implementation Plan: Features and a core

**Branch**: `claude/zealous-pascal-qk9t80` | **Date**: 2026-12-04 | **Spec**: [spec.md](spec.md) | **ADR**: 0043 (Accepted)

## Summary

> As built: the plan below was written before ADR 0043's decisions 17
> to 33 and `contracts/core.md`. The work landed as one pull request in
> eight phases (`tasks.md`), each feature ported onto a finished core and
> the old code deleted, rather than parts A to G behind a shrinking
> layer list. Feeds became `news` (d27); the gateway's schema is one
> fresh definition (d30); the layout is `contracts/core.md` §1. The
> spec's "As built" section lists the rest.

The gateway's code becomes two parts: a core and features (one folder
and one declaration each). The core is exactly the things a feature
declares into (the kernel and runs, with the scheduler and the chat
relay; the card model; the index; file references; hooks and deferred
work) and the ports and shared seams. The work is a long move with no
change in behaviour, so it lands behind a guard: a layer test that
lists today's violations and only lets the list shrink.

Seven parts, in this order. Only **A** is planned to the file level.

- **A** the vocabulary, the folder layout and the layer test. No code
  moves.
- **B** the kernel's entry point for actions and the declaration, with
  the agent's call path on it. No feature moves.
- **C** memory moves, as the proof of the shape: one folder, one
  declaration, its three surfaces on one handler each. With it come
  the parts of the core it declares into: the card model, the index
  and the generic client for commands.
- **D** the hooks, each replacing its private routes.
- **E** runs become the core's, with their record and the scheduler;
  long tasks become goals, and `schedule` and `goal` are ordinary
  features.
- **F** the other features move, one per pull request. File references
  become the core's before the first feature that issues one moves.
- **G** `search` and `geo` become four features.

From part B on, each table that lists features is derived from the
declarations as its features move, and goes when the last one has
(spec FR-009).

The open questions in [spec.md](spec.md) are decided before the part
that needs them: 1 and 2 before C, 3 and 4 before D, the names before
G.

## Technical Context

**Language/Version**: Rust (workspace edition, `#![forbid(unsafe_code)]`)

**Primary Dependencies**: none new in part A. A connection pool is a candidate for open question 1 and needs its own justification there.

**Storage**: no schema step in part A. Later parts move tables between modules, not between databases; any schema change bumps `sesh_core::SCHEMA_VERSION` as usual.

**Testing**: `make check` for every part; the stack tests one at a time for each moved feature (`memory_stack` for part C); CI is the final check.

**Constraints**: no behaviour change except names (the `goal` tools of part E, the four features of part G, a command named for its feature); one feature per pull request; the gateway stays one crate until its modules are acyclic.

## Constitution Check

*Passes. No principle changes.*

- **I (the control plane is the only trusted zone)**: unchanged. Features run in the trusted plane, in Rust; the kernel is where authority is exercised.
- **II (one way out)**: unchanged. Tools stay exactly what the Code Mode MCP exposes; outbound requests become the kernel's.
- **III (agents never see secrets)**: strengthened. Only the kernel reads the secret store; a feature gets a narrowed handle.
- **IV (per-user isolation)**: strengthened. The kernel derives the owner for every action from every surface, not only for agent calls.
- **V (side effects need approval)**: unchanged for agents. A gate applies only to an agent's change. A card's button is the person's answer to an ask or the person acting; when the person acts no gate applies, as on today's cards and pages, and the audit always does.
- **VI (agent content never trusted)**: unchanged. A before-a-turn hook's text is untrusted by contract; effects are never authored by the agent. When a table of words is derived, a word on a card or an approval stays fixed text by type.
- **VII (local-first)**: unchanged. No new outside reach; part G renames the reach to four services that exist today.
- **VIII (adopt before build)**: unchanged rule, new placement. Still one module per component; the component map's entry for SearXNG, Kiwix, Open-Meteo and Nominatim becomes four.
- **IX (swappable inference)**: unchanged. The model channel stays the gateway's only way to a model, and becomes the kernel's.
- **X (every guarantee is executable)**: the layer test is added first. Every check that names a module follows it when it moves. A completeness check on a hand-written table gives way only to the type that derives the table.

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
│                # effects and notices
├── runs/        # a run, its record, its end states, waiting on a
│                # person, posting a result
├── scheduler/   # starts the runs no message starts
├── relay/       # starts a run from a person's message; the reply
├── cards/       # the card model, grants, delivery
├── index/       # everything a person has that can be found
├── refs/        # file references: ids, owner and agent, expiry
├── hooks/       # the closed list; deferred work and its supervisor
├── ports/       # the addresses the gateway listens on
└── seams/       # Postgres, Infisical, ntfy, the model router,
                 # Open WebUI, the executor
features/
├── mod.rs       # the registry: one line a feature
├── memory/      # first to move
├── library/     # the tools and commands that search the index
├── files/
├── docs/        # with its seam to Paperless
├── news/        # with its seam to Miniflux
├── browser/     # with its seam to the browser (CDP)
├── schedule/
├── goal/        # today's `task`
├── web/ wiki/ weather/ places/   # names open; a seam each
└── testgate/    # test stacks only
```

Where today's modules go:

| Today | Goes to |
| --- | --- |
| `calls.rs`, `audit.rs`, `approvals/`, `policy.rs`, `secrets.rs`, `owners.rs`, `capability.rs`, `limits.rs`, `redact.rs`, `model.rs`, `notify.rs` | the kernel, or a core seam where it reaches a component |
| `schedule/run.rs`, `Gateway.runs`, the `tasks` table, `task_steps` with `task::record_step` and `task::already_made`, the turns of `relay/turns.rs` | runs |
| `schedule::scheduler` | the scheduler |
| `relay.rs`, `relay/` | the relay, without what it knows of memory, files, tasks and the browser |
| `pages/card/`, the grants and `pages::framed_page` | the card model |
| `index/` | the index; its kinds come from declarations |
| `refs.rs`, `connectors::attachment` and `connectors::file_bytes` | file references; each source's bytes go to the feature that issues it |
| `listen.rs`, `auth.rs`, `mcp.rs`, `main.rs`'s listeners | ports |
| `db.rs`, `webui_chats.rs`, `executor.rs` | core seams |
| `connectors/memory.rs`, `pages/memory.rs`, `pages/my_memories.rs` | `features/memory/` |
| `connectors/library.rs`, `pages/search.rs` | `features/library/` |
| `connectors/files.rs`, `files/`, `pages/files.rs` | `features/files/` |
| `connectors/docs.rs`, `connectors/feeds.rs`, `pages/feeds.rs` | `features/docs/`, `features/feeds/` |
| `browser/`, `pages/logins_card.rs`, `pages/credential_card.rs` | `features/browser/` |
| `connectors/schedule.rs`, the rest of `schedule/`, `pages/schedules*.rs`, `pages/my_schedules.rs` | `features/schedule/` |
| `connectors/task.rs`, the rest of `task/` (`long_tasks`), `pages/tasks.rs` | `features/goal/` |
| `connectors/search.rs`, `connectors/geo.rs`, the `Upstream` in `connectors/mod.rs` | the four of part G |

Outside the gateway:

- **Commands.** Today the CLI has a module for each feature's commands
  (`crates/sesh-cli/src/memory.rs`, `feed.rs`, `files.rs`,
  `schedule.rs`, `task.rs`, `search.rs`). One generic client replaces
  them: it asks the gateway what a feature's commands are and runs the
  one named. Commands that belong to no feature (`up`, `doctor`,
  `backup`, `user`, `agent` and their like) stay as they are.
- **Fakes and eval tasks.** A feature's fake and its adversarial eval
  task carry its name, so removing it is its folder, its registry line
  and those two. Today's names don't all match
  (`fake_miniflux.rs` for feeds, `fake_paperless.rs` for docs,
  `inject-task`); each is renamed when its feature moves.

The tables that list features today, each derived from the
declarations when its features have moved (spec FR-009):

| Table | Today |
| --- | --- |
| the features' names | `sesh_core::CONNECTOR_NAMES` |
| whether a change's reply confirms it | `connectors::CONFIRMS` |
| what an approval shows first | `APPROVAL_DISPLAY` in `connectors/mod.rs` |
| an approval's question and buttons | `approvals::render::WORDS` |
| a card's line in a reply | `relay::lines::LINES` |
| the framed prefixes | `pages::framed_page` |
| the card kinds and fixtures | `CardKind`, `card::fixtures` |
| the index's kinds | `index/kinds.rs` |
| each feature's store | the `Gateway` struct's fields |
| the background jobs | the `tokio::spawn` lines of `main.rs` |

What each table guarded is kept by types, and one test prints every
feature's words for review.

One thing ADR 0043 does not list: a feature declares its tables, and
today `deploy/postgres/gateway.sql` and `up::STEPS` name them. This is
settled with open question 1, before part C.

## The layer test (part A)

In `crates/sesh-cli/tests/principles.rs`, beside the component map and
reusing its `sources("sesh-gateway")`:

- **`PARTS`**: a map from each source path (a file, or a folder with a
  trailing `/`) to `Core` or `Feature(name)`, and for each feature the
  module paths that name it (`crate::connectors::memory`,
  `connectors::memory::`, `crate::task::`, …). The index, file
  references, the card model, runs and the scheduler are `Core`. The
  map uses today's names: `task` is the feature that becomes `goal`.
- **`KNOWN`**: today's violations, each `(file, feature named)`.
- **Tests**:
  - `every_gateway_file_is_core_or_one_feature`: a file in no part
    fails.
  - `the_core_names_no_feature_and_no_feature_names_another`: a
    violation not in `KNOWN` fails, naming file and feature. The
    registry file is the one exception. No feature has a declared
    interface yet, so in part A every name of another feature counts;
    the test allows a feature's declared interface from the part that
    adds the declaration (B).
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

None in part A. Three things to justify later, each in the part that
adds it: a connection pool (open question 1), the generic client's
protocol for commands (part C), and both shapes existing side by side
between parts B and G.
