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
  index. The vector size, 384, and E5's prefixes are written into the
  code today.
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

## R4. Reranking and embedding come from the inference layer

**Decided by the household (2026-12-01).** The inference layer, the
server that already serves the chat model behind `agent-main`, also
serves an embedding model and a reranking model, so both run with the
Mac's full performance. The gateway is configured to use them. sesh
runs no model of its own for search.

**Decision.**

- Two more aliases in `sesh.toml`, beside `agent-main`: `sesh-embed`
  and `sesh-rerank`, each naming a model on the inference server
  (constitution IX: only aliases name a model).
- The gateway reaches both through the router with its own key, on the
  model channel (specs/025), as two purposes: `embed` (text in, vectors
  out) and `rerank` (a question and passages in, a score for each out).
  Neither can act; both return numbers only.
- **The `embed` container is removed** (`deploy/embed.Dockerfile`, the
  `embed` service and network, `embed.rs`'s direct calls, the CI image
  job, `SESH_REAL_EMBED`). Memory's vectors come from the `embed`
  purpose from then on. This supersedes ADR 0015's "a small CPU
  container".
- The top 30 fused candidates are reranked; the search returns the
  first 8 (or the caller's limit). The call has 1.5 seconds; past that,
  or with no `sesh-rerank` alias set, the fused order is returned and
  the reply says reranking was skipped.
- With no `sesh-embed` alias set, phrase and word search work and
  meaning doesn't; `sesh doctor` says which of the two is missing and
  what that costs.
- **Model-specific settings move to configuration**, per alias: the
  vector size; the text put before a question and before a passage
  (E5's `query:` and `passage:` are today's, written into the code);
  the similarity threshold for a meaning-only match; and memory's
  threshold for "restates an older fact".

**To verify first (T-first):** that the pinned router (LiteLLM) passes
an embeddings call and a rerank call to an OpenAI-compatible inference
server, and which rerank request shape it and the common servers
(oMLX, llama.cpp, Ollama, vLLM) accept. If the router can't carry
rerank for a given server, the fallback is the gateway calling that
server's rerank route through the router's pass-through, still with the
channel's key and never directly.

**Which models** is the operator's choice, made by measuring on the
reference machine with the fixture set (R9). The repository names none.

**Alternatives.** A `rerank` container and the existing `embed`
container inside sesh's stack (this plan's first version): works out of
the box and in CI, but runs on the CPU in a container, beside a GPU
that would do it many times faster, and adds a component. Rejected by
the household. Reranking with the chat model: seconds per search.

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
  merging and forgetting live. `duplicate_of` keeps its rule but reads
  the fact's vector from the index (one vector per fact, one place),
  with its threshold now a setting (R4); `memories.embedding` is no
  longer written.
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
- **`search_stack`** (CI, stub models): the stub answers the `embed`
  and `rerank` purposes with deterministic vectors and scores, so every
  mechanism is tested end to end through the router: the three lists,
  the tiers, scoping, time to live, both models missing.
- **Quality is measured on the reference machine**, where the real
  models are: `sesh search check` runs the fixture set against the
  configured aliases and reports SC-001, SC-002 and the time per
  search. This is the constitution's reference tier; like #70 it can't
  run in CI. Its result is recorded in `docs/research/`.
- **`memory_stack`** unchanged, on the new path.
- **Eval:** `library-fact`, and `inject-library`.

## R9a. A tiny inference stand-in for CI (to explore)

**Idea (the household, 2026-12-01).** CI has no inference layer, so it
can't show that real vectors and real scores flow end to end. A
lightweight stand-in with tiny models could: a test-only service that
answers the `sesh-embed` and `sesh-rerank` aliases through the router,
as the Mac's server does in a household.

**What it would buy.**

- The real request and reply shapes through the router, rerank
  included: the thing R4 says must be verified is then checked on every
  run instead of once by hand.
- Real meaning: the fixture set can run in CI with a lower bar than
  SC-001 (a floor that catches a broken split, fusion or prefix), which
  made-up vectors can't.
- A changed vector size and a rebuild exercised for real.

**What it wouldn't.** The household's models' quality and speed; that
stays `sesh search check` on the reference machine.

**Starting point.** The embedding image this feature retires from the
product (`deploy/embed.Dockerfile`: text-embeddings-inference with
`multilingual-e5-small`, pinned by revision and file hashes) is already
such a stand-in. Kept as a test-only image and joined by a small
multilingual cross-encoder for reranking, it would be the tiny stack.

**To settle in the first tasks.**

- One server for both models, or two small ones: text-embeddings-
  inference serves one model per process; a server that holds several
  would be one container.
- A tiny chat model in the same stand-in (the household, 2026-12-01:
  yes, if it is tiny). It would prove the real path for chat and for
  specs/025's text purposes: the router, streaming, the wire format of
  a tool call. It can't replace the stub's scripted conversations,
  which the stack tests need to be exact; tests against it assert only
  what a tiny model can be relied on for (an answer came, in the right
  shape). Whether a tiny vision model can stand in for specs/027's
  file reading is tried at the same time.
- Image size, CI time, and each model's licence.
- That it is test-only: in the stub overlay, never in `compose.yaml`,
  and reached only as the router's backend for the two aliases.

**Decision for now.** `search_stack` is written against the two
aliases, not against how they are served, so it runs unchanged on the
stub's made-up numbers or on the tiny stack. Which one CI uses is
decided when the stand-in has been tried.

## R10. The operator

`sesh search status` (counts by person and kind, waiting, with a time
to live, pruned, whether the two aliases answer) and `sesh search rebuild`
(marks every passage to be embedded again with the current model; text
search and old vectors serve meanwhile). Each passage records the
embedding alias's model and vector size it was made with, so a changed
model is noticed and `sesh doctor`'s `search` check says a rebuild is
due. A change of vector size rebuilds the vector column and its index;
until it finishes, search runs on phrases and words. The first `sesh
up` after this feature does exactly that for memory's existing
vectors. The index is in
the gateway's database, so backup and restore already cover it.

## R11. The model channel

**Decision.** This feature depends on specs/025: the channel, its key
and its rules. It registers two purposes there, `embed` and `rerank`,
which return vectors and scores rather than text. They are immediate
purposes (a person or an agent is waiting), and the worker that embeds
waiting passages uses `embed` as a background purpose, so it yields to
chats. specs/025's spec gains the "scores" kind of result.

