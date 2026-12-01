---
description: "Task list for feature 027: search across everything a person has"
---

# Tasks: Search across everything a person has

**Input**: `specs/027-search/` (spec, plan, research, data-model, contracts, quickstart)

**Depends on**: specs/026 (the model channel), merged.

**Tests**: required (constitution X); each is written before the code it checks.

## Slice 1: the index, on phrases and words

- [x] T001 ADR `docs/decisions/0034-search.md`. `sesh-core`: `SearchSettings` (`[gateway.search]`, data-model.md) with its bounds, `library` in `CONNECTOR_NAMES`, `SCHEMA_VERSION` 7, with tests.
- [x] T002 Schema step 7: `deploy/postgres/steps/7.sql` (`index_items`, `index_passages`, their indexes, the vector column sized from `dimensions`) and the step in `up::STEPS`, with the step's tests.
- [x] T003 Tests first, then `crates/sesh-gateway/src/index/kinds.rs` and `passages.rs`: registered kinds (a test kind; an unregistered kind fails); splitting a body into passages of `passage_chars` with overlap, each with its place; passage 0 is the title and short fields; a body over the limit is marked `cut`.
- [x] T004 Tests first, then `index/mod.rs`, the store in memory and in Postgres: `put` replaces an item whole in one transaction; `remove`; `remove_all`; `ttl` and the kind's default; an expired item is never returned; the sweep prunes and counts; a passage's owner always equals its item's.
- [x] T005 Tests first, then `index/query.rs`: the question parsed by the gateway (quotes and words, never a query language); the phrase list (`phraseto_tsquery('simple')`) and the words list; fusion with the phrase list counted twice; phrase hits first; `kind`, `in` and `limit`; `more`.
- [x] T006 Tests first, then `connectors/library.rs`: `library.search` as contracts/connector.md; a read in `effects()`, no policy row; the audit row without the query or a passage; replies as untrusted data. Negative tests: another person's item by `in`, by `kind`, by counts and by `more`; an unknown kind. The registry and connector tests pass with `library`. With it, because a connector can't ship without them: memory's facts written through to the index as kind `memory` (and a trigger so a forgotten fact leaves it in the same transaction), and the eval's `library-fact` and `inject-library` with the stub's scripts.

## Slice 2: meaning and reranking

- [x] T007 Tests first, then `index/models.rs`: the `embed` and `rerank` purposes registered in `model::PURPOSES`, with `query_prefix` and `passage_prefix`; calls typed so no connector method names a purpose.
- [x] T008 Tests first, then `index/worker.rs`: embeds what is waiting, in the background slot, and records `embed_model`; a passage with no vector is found by phrase and words only; `rebuild` marks passages again and rebuilds the column when `dimensions` changed.
- [x] T009 Tests first, then `index/query.rs`: the meaning list with `min_similarity`; three-way fusion; the two tiers; reranking the best `candidates` within `rerank_ms`, else the fused order with `reranked: false`; `meaning: false` when no embedding model answers; `matched` on each result. The fixture set (`crates/sesh-gateway/src/index/fixture/`: the manual, the facts, the questions) with stub vectors and a fake reranker.
- [x] T010 `crates/sesh-stub-llm`: rerank answers beside its embeddings, repeatable. `config.rs` and `up/`: `dimensions` required once `sesh-embed` is set.
- [x] T011 `/admin/search/status` and `/admin/search/rebuild`; `crates/sesh-cli/src/search.rs`: `sesh search status|rebuild|check` (the fixed question set in a scratch owner, removed afterwards; nothing prints a title, a passage or a query); `sesh doctor`'s `search` check. Tests for each.
- [x] T012 `crates/sesh-cli/tests/stack/search.rs` (`search_stack`) and its CI job: phrase, words and meaning through `execute`; one person can't find another's; time to live; reranking skipped when the alias is unset; status and rebuild; on the inference stack, real vectors of the configured size and a real rerank.

## Slice 3: memory on the index; the embedding container removed

- [x] T013 Tests first, then `connectors/memory.rs`: `recall` and the runtime's call before a turn run on the index (the `memories` table, merge and profile rules unchanged); "restates an older fact" reads vectors from the index; `memories.embedding` is no longer written.
- [x] T014 Remove sesh's embedding container: `embed.rs` (its vector helpers move to `index/`), `deploy/embed.Dockerfile`, the `embed` service and network in the Compose files and `layout.rs`, `SESH_REAL_EMBED`, the `embed` dev image and its CI artifact, the component map's row; `memory_stack` and `network_stack` updated first.
- [x] T015 `eval_stack` with the two new tasks (31 tasks, suite version 10).
- [x] T016 Backup and restore carry the index (`ops_stack` recalls a fact through the index after a restore, and counts its items). The architecture document and its diagram (the embedding container leaves; the index appears), `AGENTS.md`, `principles.rs`.
- [x] T017 `make check`; `make images`; `make stack-test` for `search_stack`, `memory_stack`, `network_stack`, `eval_stack`, `ops_stack`, `channel_stack`, one at a time.

## Dependencies

T001 → T002 → T003 → T004 → T005 → T006 (slice 1 is usable alone) → T007 → T008 → T009 → T010 → T011 → T012 → T013 → T014 → T015 → T016 → T017.
