# Implementation Plan: Search across everything a person has

**Branch**: `claude/inspiring-mccarthy-0cn860` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/026-search/spec.md`

## Summary

The gateway gains one per-person index in its own database and one
search over it. A search matches an exact phrase, the words and the
meaning, fuses the three, and has a small local cross-encoder reorder
the best candidates, with passages that contain a quoted phrase always
first. Items are indexed in passages and may carry a time to live.
Kinds of thing register in code; memory moves onto the index as the
first, keeping its own table and rules. Agents get `library.search`;
`memory.recall` is unchanged for them. Embedding and reranking are done
by models the inference layer serves, behind two aliases, reached on
the gateway's model channel (specs/025); sesh's own embedding container
is removed.

## Technical Context

**Language/Version**: Rust (gateway, CLI, shared types), `#![forbid(unsafe_code)]`

**Primary Dependencies**: no new crates and no new service. specs/025 (the model channel) with two purposes registered here, `embed` and `rerank`, served by the inference layer behind the aliases `sesh-embed` and `sesh-rerank`. The `embed` container is removed (research R4)

**Storage**: the gateway's Postgres database (pgvector 0.8.7), schema 7: `index_items`, `index_passages`, with the vector size taken from configuration (data-model.md)

**Testing**: unit tests beside the code (memory store, stub vectors, fake reranker); a new `search_stack` on the stub's `embed` and `rerank` answers; `memory_stack` on the new path; `network_stack` (the `embed` network gone); `eval_stack`; a fixture set of 40 questions kept in the repository, run against the real models on the reference machine by `sesh search check`

**Target Platform**: the sesh stack (Docker Compose, Linux)

**Project Type**: service and CLI

**Performance Goals**: a search answers within 3 s for tens of thousands of passages (SC-005); reranking 30 passages within 1.5 s on the reference machine, or it is skipped; recall before a turn no slower than today

**Constraints**: every query scoped by the owner the gateway derives; no query, title or passage in the audit log, a notification or a log; one module per service; memory's merge and profile rules untouched

**Scale/Scope**: a household: a few people, thousands of facts and files, tens of thousands of passages. About 2,200 lines of Rust and tests. Three slices: (1) the index, matching, fusion, time to live, `library.search`, the test kind and unit fixture, on phrases and words alone; (2) the `embed` and `rerank` purposes, the configurable vector size, the two tiers, `search_stack`, `sesh search check`; (3) memory on the index, the `embed` container removed, the operator's commands and doctor check, the eval tasks, documents.

## Constitution Check

| Principle | How this holds |
| --- | --- |
| I. Control plane only trusted | the gateway owns the index and decides scope and order; the two models return numbers only, on a channel that can't act (specs/025) |
| II. One way out | `library` is a gateway connector; the runtime and executor gain no route; the gateway's only new route is specs/025's, to the router |
| III. No secrets to agents | none involved |
| IV. Per-user isolation | every row has one owner and every query filters on the owner from the caller's token; negative tests for each argument, for counts, and for `in` naming another person's item |
| V. Side effects need approval | search changes nothing; no policy row |
| VI. Agent-authored content | titles, passages and results are untrusted data: typed as such inside the gateway, behind the header for agents; kinds are code, not configuration; the question is parsed by the gateway, never run as a query language |
| VII. Local-first | embedding and reranking run on the household's own inference server; `sesh doctor` warns if either alias points anywhere else |
| VIII. Adopt before build | Postgres full-text and pgvector, already adopted, do the matching; the models come from the inference server and router already adopted; one adopted component (the embedding container) is retired |
| IX. Swappable inference | both models are aliases, as the chat model is; nothing in the code assumes a model, a vector size or a prefix; each passage records what its vector came from, and `sesh search rebuild` re-embeds |
| X. Every guarantee is executable | each FR has a unit, stack or eval test; the fixture set fails the build when search gets worse; `inject-library`; the connector rules of AGENTS.md apply to `library` |

**ADR 0033** (written with slice 1): the shared index and its kinds;
how a search matches and orders; `library.search`; embedding and
reranking from the inference layer behind aliases, and the embedding
container's removal (a component leaves: the architecture document, its
diagram, `layout.rs` and the component map change with it); memory's
recall on the index (supersedes ADR 0015's embedding decision).

No gate fails, and nothing needs justifying under Complexity Tracking:
the feature removes a component and adds none.

## Project Structure

### Documentation (this feature)

```text
specs/026-search/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── connector.md
│   └── index-and-cli.md
└── tasks.md            (/speckit-tasks)
```

### Source Code (repository root)

```text
crates/sesh-core/src/
├── lib.rs               SearchSettings, CONNECTOR_NAMES (+ library), SCHEMA_VERSION 7
└── layout.rs            the embed service and network removed

crates/sesh-gateway/src/
├── index/
│   ├── mod.rs           the store (memory and Postgres): put, remove, expiry, the sweep
│   ├── kinds.rs         registered kinds
│   ├── passages.rs      splitting a body; places
│   ├── query.rs         quotes and words; the three lists; fusion; tiers
│   └── worker.rs        embedding what is waiting; rebuild
├── index/models.rs      the embed and rerank purposes on the model channel (specs/025)
├── embed.rs             removed (its vector helpers move to index/)
├── connectors/library.rs  library.search
├── connectors/memory.rs   facts written through to the index; recall on it
└── pages/admin.rs       /admin/search

crates/sesh-gateway/tests/search_fixture/   the manual, the facts, the questions

crates/sesh-cli/src/
├── search.rs            sesh search status|rebuild|check
├── config.rs            the sesh-embed and sesh-rerank aliases
├── up/                  step 7, the vector size, the embed service removed
├── doctor/              the search check
└── eval/                library-fact, inject-library

crates/sesh-stub-llm/src/  rerank answers beside its embeddings; the scripts for the two tasks
deploy/                  embed.Dockerfile and the embed service removed, postgres/steps/7.sql
docs/                    ADR 0033, the architecture document and diagram, AGENTS.md
```

**Structure Decision**: an `index/` module in the gateway beside
`schedule/` and `task/`, and a connector under `connectors/`, as the
repository already does. Model calls go only through specs/025's
channel.

## Complexity Tracking

None.
