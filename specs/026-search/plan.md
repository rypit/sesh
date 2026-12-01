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
`memory.recall` is unchanged for them. The reranker is a second
instance of the embedding service sesh already runs.

## Technical Context

**Language/Version**: Rust (gateway, CLI, shared types), `#![forbid(unsafe_code)]`

**Primary Dependencies**: no new crates. One new service, `rerank`: text-embeddings-inference (already adopted for `embed`) with a multilingual cross-encoder baked into a sesh-built image; the model is chosen by measurement (research R4)

**Storage**: the gateway's Postgres database (pgvector 0.8.7), schema 7: `index_items`, `index_passages` (data-model.md)

**Testing**: unit tests beside the code (memory store, stub vectors, fake reranker); a fixture set of 40 questions kept in the repository; a new `search_stack` with the real models; `memory_stack` unchanged on the new path; `network_stack`; `eval_stack`

**Target Platform**: the sesh stack (Docker Compose, Linux)

**Project Type**: service and CLI

**Performance Goals**: a search answers within 3 s for tens of thousands of passages (SC-005); reranking 30 passages within 1.5 s on the reference machine's CPU, or it is skipped; recall before a turn no slower than today

**Constraints**: every query scoped by the owner the gateway derives; no query, title or passage in the audit log, a notification or a log; one module per service; memory's merge and profile rules untouched

**Scale/Scope**: a household: a few people, thousands of facts and files, tens of thousands of passages. About 2,200 lines of Rust and tests. Three slices: (1) the index, matching, fusion, time to live, `library.search`, the test kind and unit fixture; (2) the `rerank` service, the two tiers, the fixture set in `search_stack`, the model choice; (3) memory on the index, the operator's commands and doctor check, the eval tasks, documents.

## Constitution Check

| Principle | How this holds |
| --- | --- |
| I. Control plane only trusted | the gateway owns the index and decides scope and order; the two model services return numbers only and can reach nothing |
| II. One way out | `library` is a gateway connector; the runtime and executor gain no route; `rerank` has no route but its pair network |
| III. No secrets to agents | none involved |
| IV. Per-user isolation | every row has one owner and every query filters on the owner from the caller's token; negative tests for each argument, for counts, and for `in` naming another person's item |
| V. Side effects need approval | search changes nothing; no policy row |
| VI. Agent-authored content | titles, passages and results are untrusted data: typed as such inside the gateway, behind the header for agents; kinds are code, not configuration; the question is parsed by the gateway, never run as a query language |
| VII. Local-first | embedding and reranking are local services; nothing a person has leaves the stack |
| VIII. Adopt before build | Postgres full-text and pgvector, already adopted, do the matching; text-embeddings-inference, already adopted, does reranking as a second instance reached only through `rerank.rs` |
| IX. Swappable inference | both models sit behind services the operator can repoint; each passage records the model its vector came from, and `sesh search rebuild` re-embeds |
| X. Every guarantee is executable | each FR has a unit, stack or eval test; the fixture set fails the build when search gets worse; `inject-library`; the connector rules of AGENTS.md apply to `library` |

**ADR 0033** (written with slice 1): the shared index and its kinds;
how a search matches and orders; `library.search`; the `rerank` service
and its network (a new component: the architecture document, its
diagram, `layout.rs` and the component map change with it); memory's
recall on the index (amends ADR 0015).

No gate fails. One complexity to justify, below.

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
├── lib.rs               SearchSettings, CONNECTOR_NAMES (+ library), SCHEMA_VERSION 7, upstreams.rerank
└── layout.rs            the rerank service and its pair network

crates/sesh-gateway/src/
├── index/
│   ├── mod.rs           the store (memory and Postgres): put, remove, expiry, the sweep
│   ├── kinds.rs         registered kinds
│   ├── passages.rs      splitting a body; places
│   ├── query.rs         quotes and words; the three lists; fusion; tiers
│   └── worker.rs        embedding what is waiting; rebuild
├── rerank.rs            seam: the only calls to the rerank service
├── embed.rs             unchanged seam
├── connectors/library.rs  library.search
├── connectors/memory.rs   facts written through to the index; recall on it
└── pages/admin.rs       /admin/search

crates/sesh-gateway/tests/search_fixture/   the manual, the facts, the questions

crates/sesh-cli/src/
├── search.rs            sesh search status|rebuild
├── up/                  step 7, the rerank service, relax and stub
├── doctor/              the search check
└── eval/                library-fact, inject-library

crates/sesh-stub-llm/src/  a fake /rerank; the scripts for the two tasks
deploy/                  rerank.Dockerfile, compose.yaml, postgres/steps/7.sql
docs/                    ADR 0033, the architecture document and diagram, AGENTS.md
```

**Structure Decision**: an `index/` module in the gateway beside
`schedule/` and `task/`, a connector under `connectors/`, and one seam
module for the new service, as the repository already does.

## Complexity Tracking

| Addition | Why needed | Simpler alternative rejected because |
| --- | --- | --- |
| A second model service (`rerank`) | reordering candidates by reading them against the question is what puts the right passage in the first three for a small model (FR-003, SC-001) | fusion alone is the fallback, not the target; the chat model as reranker ties up the household's one large model on every search (research R4) |
