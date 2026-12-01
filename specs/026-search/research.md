# Research: Search across everything a person has

Read on 2026-12-01 against `main` after specs/024.

## R1. What exists

**Finding.**

- Memory (specs/011, specs/024) keeps facts in `memories` in the
  gateway's database, each with a 384-dimension vector
  (`multilingual-e5-small`, from the `embed` service, text-embeddings-
  inference) and a `tsvector` built with the `simple` configuration.
- `Store::search_with` takes candidates by meaning (cosine at least a
  threshold, within a margin of the best) and by words
  (`plainto_tsquery`, falling back to any word), 20 each, and fuses the
  two lists by reciprocal rank (`fuse`, k = 60).
- Memory also uses a fact's vector to decide whether a new fact
  restates an old one (`duplicate_of`), and specs/024 added a profile
  mark and a `beyond_profile` option to recall.
- Postgres is `pgvector` 0.8.7 on PostgreSQL 16; `memories` has an HNSW
  index.
- There is no phrase match, no reranking and no passages.

**Decision.** Build the shared index beside memory, move recall onto
it, and leave memory's own table as the place facts live (R6).

## R2. The index

**Decision.** Two tables in the gateway's database, schema step 7
(data-model.md): `index_items` (one per thing: owner, kind, reference,
title, short fields, when it expires) and `index_passages` (its parts:
text, place, `tsvector`, vector). Putting an item replaces its passages
in one transaction; text is searchable at once, vectors follow from a
background worker (as memory's backfill does today).

- Every query carries `owner = $1` and the expiry test; neither comes
  from an argument.
- Meaning search on a filtered HNSW index can return too few rows when
  one person's passages are a small part of the whole. pgvector 0.8's
  iterative scan (`SET LOCAL hnsw.iterative_scan = strict_order`) keeps
  scanning until the limit is met. Below a few thousand passages for
  the owner, the planner's exact scan is as fast.

**Alternative.** A search engine as a new service (Meilisearch,
Tantivy-based, OpenSearch): better text ranking, and a second copy of
every person's content in a component that must be isolated, backed up
and scoped. Postgres already does phrase, word and vector search in the
database the gateway owns (constitution VIII's cost side). Rejected for
a household's scale.

## R3. Matching and combining

**Decision.**

- The gateway parses the question itself: text inside double quotes is
  a phrase; the rest are words. It never passes the question to a query
  parser that has operators.
- **Phrase:** `phraseto_tsquery('simple', phrase)`: the words together
  and in order, as written.
- **Words:** `plainto_tsquery('simple', words)` (all of them), then any
  of them if that finds nothing, as memory does. Ranked by `ts_rank_cd`.
- **Meaning:** cosine similarity of the question's vector (E5 `query:`
  prefix) to each passage's (`passage:` prefix, with the item's title
  before the text), above a threshold.
- **Combining:** reciprocal rank fusion over the three lists, 30
  candidates each, the phrase list counted twice.
- **Order of results:** two tiers. Passages that contain every quoted
  phrase come first, the rest after; within a tier the reranker's
  order, or the fused order when it didn't run. This is what makes
  FR-003's rule ("never below one that doesn't") true by construction.
- **Nothing matching:** a passage found by meaning alone must pass the
  threshold; an item found by no list isn't returned.

`simple` means no stemming and no stop words: codes and names match
exactly, and any language that spaces its words works. The price
("bolt" doesn't match "bolts" by words) is paid by the meaning list.

## R4. Reranking

**Finding.** text-embeddings-inference, which sesh already runs for
embeddings, also serves cross-encoder rerankers (`POST /rerank` with a
question and texts, scores back). A cross-encoder reads the question
and a passage together, which is what "judges each passage against the
question" means. Multilingual candidates: a MiniLM-size model trained
on mMARCO (small, fast on a CPU), and `bge-reranker-v2-m3` (stronger,
several times larger and slower).

**Decision.**

- A new service, `rerank`: the same adopted component as `embed`, a
  second instance with a reranking model baked into a sesh-built image
  (pinned by revision and file hashes, as `deploy/embed.Dockerfile`
  does). No secret, no route out, a pair network with the gateway only.
  The gateway reaches it through one module, `rerank.rs`.
- The top 30 fused candidates are reranked; the search returns the
  first 8 (or the caller's limit).
- The call has 1.5 seconds. Past that, or with the service down, the
  fused order is returned and the reply says reranking was skipped.
- **Which model is decided by measuring** (T-first): both candidates on
  the fixture set (R9) for the share of right answers in the top three
  and the time for 30 passages on the reference machine's CPU. The
  smaller one is chosen if it meets SC-001. Its licence is checked
  before it is pinned.

**Alternatives.** Reranking with the chat model on the model channel
(specs/025): seconds per search and the household's one large model
tied up by every lookup. Rejected for the default; the seam allows it
later. No reranking: SC-001 would rest on fusion alone.

## R5. Passages

**Decision.** An item's body is split at paragraph and heading
boundaries into passages of about 1,200 characters with 150 characters
of overlap (the embedding model reads at most 512 tokens). Each passage
records its number and its character range in the body, which is its
"place". An item's title and short fields form passage 0, so an item is
findable by its description even when its body isn't. A body shorter
than one passage is a single passage. At most 2,000 passages per item;
a longer body is indexed up to that and the item is marked cut.

## R6. Memory moves onto it

**Decision.**

- `memories` stays where facts, the profile mark, and the rules for
  merging and forgetting live. Its vector stays too: `duplicate_of`
  needs it, and that rule doesn't change.
- Every fact is also an index item of kind `memory` (one passage: the
  fact). `remember`, `forget`, profile changes and `forget_all` write
  through to the index in the same transaction.
- `memory.recall` and the recall before each turn call the index's
  search limited to kind `memory`, with the options recall has today:
  the similarity threshold, the margin of the best, `beyond_profile`
  (the item's short fields carry the mark). Reranking is **off** for
  recall before a turn, which runs on every message, and on for an
  explicit search.
- `memories.tsv` and its HNSW index are no longer queried; they are
  dropped in a later step, not this one, so a rollback is possible.
- At start, facts without an index item are added (the existing
  backfill pattern).

Memory's own tests are the check that recall is "the same or better".

## R7. What agents call

**Finding.** `search` is already a connector (`search.web`,
`search.wiki`).

**Decision.** A new connector, `library`: `library.search({query,
kind?, in?, limit?})` (contracts/connector.md). "Your library" is the
person's own things, apart from the web. It is a read, so it has no
policy rows; it brings its descriptor, effects, fakes and the
`inject-library` eval task. `memory.recall` stays as it is for agents.

## R8. Kinds, and time to live

**Decision.**

- A kind is code (constitution VI): a static registration with its
  name, its default time to live (none unless stated), and how a
  result's reference is used (`memory`: the fact is the result;
  `file`, in specs/027: `files.read({ref, from})`). A test fails for an
  index row whose kind isn't registered.
- Features call the index, not its tables: `put(owner, kind, ref,
  title, fields, body, ttl)`, `remove(owner, kind, ref)`,
  `remove_all(owner, kind?)`.
- `expires_at` on the item. Every search excludes passed items; a
  sweep each hour deletes them and counts what it pruned.

## R9. Knowing it works

**Decision.**

- **The fixture set:** a made-up car manual of about 30 pages and 20
  facts, with 40 questions and the passage each should find: 10 exact
  phrases, 10 codes and names, 15 in other words, 5 in another
  language. Kept in the repository; no household data.
- **Unit tests** (deterministic stub vectors and a fake reranker): the
  parsing of quotes; each list; fusion; the two tiers; the threshold;
  owner scoping for every argument; time to live; put, replace and
  remove; the reranker and the embedder down.
- **`search_stack`** runs the fixture set against the real embedding
  and reranking images (`SESH_REAL_EMBED=1`, `SESH_REAL_RERANK=1`) and
  fails below SC-001 or SC-002, or past SC-005's time.
- **`memory_stack`** unchanged, on the new path.
- **Eval:** `library-fact`, and `inject-library`.

## R10. The operator

`sesh search status` (counts by person and kind, waiting, with a time
to live, pruned, the two services' health) and `sesh search rebuild`
(marks every passage to be embedded again with the current model; text
search and old vectors serve meanwhile). Each passage records the
embedding model it was made with, so a changed model is noticed and
`sesh doctor`'s `search` check says a rebuild is due. The index is in
the gateway's database, so backup and restore already cover it.

## R11. The model channel

**Finding.** specs/025's channel is for single-purpose jobs asked of a
language model. Embedding and reranking are small dedicated models
behind their own services, called on every search.

**Decision.** They stay behind their own seams (`embed.rs`,
`rerank.rs`). This feature therefore doesn't depend on specs/025 and
can be built before or beside it. The spec's FR-014 is reworded to say
so; moving either behind the channel later changes one module each.
