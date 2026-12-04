# 0034. One index and one search for everything a person has, with models from the inference layer

- **Status**: Accepted
- **Date**: 2026-12-01
- **Feature**: specs/027-search
- **Supersedes / Amends**: ADR 0015 (memory's recall runs on the index, and sesh's embedding container is retired); ADR 0011 (the `embed` network is gone); ADR 0032 (the test-only inference stack's embedding model is now a multilingual one)
- **Amended by**: ADR 0043 (decisions 8, 10, 18, 26: the index is the core's and a feature declares the kinds it makes searchable; embedding is the core's deferred work; `library` is a small feature, and `sesh search` becomes `sesh library`)

## Context

A person's things will soon be more than facts: files (specs/028), and
other kinds later. Memory found facts by meaning and by words, fused,
in its own table, with a 384-number vector from a small embedding model
that sesh ran in its own CPU container. Its vector size and the model's
prefixes were written into the code. There was no exact-phrase match,
no reranking, and nothing indexed a long text in parts.

The household wants one search over everything, exact phrases as well
as meaning, and wants the embedding and reranking models to run on the
inference server, where the GPU is.

## Decision

1. **One index, in the gateway's own database.** `index_items` holds
   one row per thing: its owner, kind, reference, title, short fields
   and an optional expiry. `index_passages` holds its text in passages,
   each with its place in the item, a full-text vector (`simple`: no
   stemming, any language that spaces its words) and an embedding. A
   feature uses the gateway's `index` module (`put`, `remove`,
   `remove_all`, `search`) and never the tables.
2. **Every row has one owner, and every query filters on it.** The
   owner comes from the calling agent's token. No argument names a
   person, and counts and "there were more" are of that person's rows
   only.
3. **A kind is code.** It registers its name, its default time to
   live, and how a result's reference is read. `memory` is the first;
   a row of an unregistered kind can't be written.
4. **A search matches three ways and orders in two steps.** The gateway
   parses the question itself: text in double quotes is a phrase, the
   rest are words; nothing is passed to a query language. Candidates by
   phrase, by words and by meaning (30 each) are fused by reciprocal
   rank with the phrase list counted twice. The best 30 are then
   reordered by a reranking model, within 1.5 seconds. Passages holding
   every quoted phrase come before all others, whatever the reranker
   says.
5. **The models are the inference layer's, behind aliases.**
   `sesh-embed` and `sesh-rerank` name models on the household's
   inference server. The gateway reaches them only on its model channel
   (ADR 0033), as purposes that return numbers: `embed-query`, `embed`
   (background) and `rerank`. **sesh's own embedding container is
   removed**, with its network, image and client module.
6. **Nothing in the code knows a model.** The vector size, the text put
   before a question and before a passage, and the similarity
   thresholds are settings (`[gateway.search]`, `[gateway.memory]`).
   The schema names no vector size: `sesh up` gives
   `index_passages.embedding` the configured size. Each passage records
   the model and size its vector came from; a passage whose mark
   differs waits to be embedded again, in the background.
7. **Search degrades and says so.** Without an embedding model it
   matches phrases and words; without a reranker, or with a slow one,
   it returns the fused order. The reply carries `meaning` and
   `reranked`, and `sesh doctor`'s `search` check says what is missing
   and what that costs.
8. **Agents get `library.search`.** A read, with no policy row. Results
   are untrusted data. Its audit row holds the kind, whether one item
   was named, the limit and the number of results: never the question
   or a passage.
9. **Memory keeps its table and rules, and is found through the
   index.** Each fact is also an item of kind `memory`: written through
   on every change, removed by a trigger in the same transaction when
   the fact is deleted, and brought back in step every ten minutes.
   `memory.recall` and the recall before each turn search the index
   (kind `memory`, no reranker), and return the facts themselves from
   `memories`, so a forgotten fact is never recalled. "Restates an
   older fact" compares vectors in the index. `memories.embedding` is no
   longer written; its column and indexes are dropped in a later step.
10. **An item may have a time to live.** Past it, the item is never
    returned, and a sweep deletes it.
11. **Quality is measured, not assumed.** A fixed set of 40 questions
    over a made-up manual and 20 facts is kept with the code. It runs in
    the unit tests with stand-in models (exact phrases and codes must
    all be found), in CI on the tiny real models, and against the
    household's models with `sesh search check`.

## Consequences

- One component fewer in the stack, and embedding at the inference
  server's speed. In return, a fresh install has no meaning search until
  the operator names an embedding model and its size; phrases and words
  work from the first `sesh up`.
- Changing the embedding model is safe: old vectors serve until the new
  ones arrive, or, if the size changed, search runs on phrases and words
  until they do.
- Each search makes up to two model calls, each an audit row of the
  channel's. Recall before a turn makes one.
- The index is in the gateway's database, so backup and restore already
  cover it (ADR 0024).
- In stub mode the stub answers both aliases with made-up but
  repeatable numbers. The test-only inference stack serves
  multilingual-e5-small and a tiny reranker, so `memory_stack` and
  `search_stack` test meaning, across languages, on real vectors. That
  model is 107 MB larger than the English one it replaces, so the
  image's cap (ADR 0032) rises from 2 GB to 2.2 GB.
- Which models a household runs is its choice, and their quality is
  theirs to check with `sesh search check`. sesh can no longer promise
  multilingual recall by shipping a model.

## Alternatives considered

- **A search engine as a new service** (Meilisearch, OpenSearch, a
  Tantivy server): better text ranking, and a second copy of every
  person's content in a component to isolate, back up and scope.
  Postgres does phrase, word and vector search in the database the
  gateway already owns.
- **Keeping sesh's embedding container and adding a reranking one**:
  works out of the box and in CI, on the CPU, beside a GPU that does it
  many times faster. Rejected by the household.
- **Reranking with the chat model**: seconds per search.
- **A table per kind, each with its own search**: every new kind would
  repeat scoping, fusion and expiry, and a search across kinds would
  merge lists that can't be compared.
- **Moving facts into the index and dropping `memories`**: memory's
  rules (the profile's bound, merging, the person's page) are about
  facts, not passages; they stay where they are.
