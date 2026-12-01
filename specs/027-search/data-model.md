# Data model: Search across everything a person has

Schema step 7 of the gateway's database (`deploy/postgres/steps/7.sql`).
The gateway's role reads and writes both tables; no other role does.

## `index_items`

| Field | Type | Notes |
| --- | --- | --- |
| `id` | uuid, primary key | |
| `owner` | text | The person. Every query filters on it. |
| `kind` | text | A registered kind (`memory`; `file` with specs/028). |
| `ref` | text | The kind's own reference to the thing. Unique with `owner` and `kind`. |
| `title` | text | Untrusted. |
| `fields` | jsonb | Short fields the kind gives (for a file: description, subjects; for a fact: its profile mark). |
| `cut` | boolean | The body was longer than the passage limit. |
| `expires_at` | bigint, null | Seconds; null never expires. |
| `updated_at` | bigint | |

## `index_passages`

| Field | Type | Notes |
| --- | --- | --- |
| `id` | bigserial, primary key | |
| `item` | uuid | References `index_items(id)`, deleted with it. |
| `owner` | text | Copied from the item, so every search filters one table. |
| `kind` | text | Copied from the item. |
| `seq` | int | 0 is the title and short fields; the body's passages follow. |
| `starts`, `ends` | int | The passage's character range in the body. |
| `text` | text | Untrusted. |
| `tsv` | tsvector | Generated: `to_tsvector('simple', text)`. |
| `embedding` | vector(*n*), null | *n* is the configured vector size; `sesh up` adds the column, so the schema names no size. Null until the worker has embedded it. |
| `embed_model` | text, null | The model and size the vector came from. |

Indexes: `gin (tsv)`; `hnsw (embedding vector_cosine_ops)`;
`(owner, kind)`; `(item, seq)`; `index_items (expires_at)` where not
null.

## Rules

- An item's passages are replaced as a whole, in one transaction with
  the item's row.
- A search returns a passage only if its item's `owner` is the caller's
  and `expires_at` is null or in the future.
- Removing an item removes its passages (and so its text and vectors).
- A passage with no vector is found by phrase and words only.
- `owner` on a passage always equals its item's (written together,
  never updated alone); a test checks no row disagrees.

## Kinds (code, not data)

| Kind | Reference | Title | Fields | Body | Default time to live |
| --- | --- | --- | --- | --- | --- |
| `memory` | the fact's id | none | `profile` | the fact | none |
| `file` (specs/028) | the file's reference | its name | description, subjects | its text | none |

## Settings (`[gateway.search]`)

| Setting | Default | Notes |
| --- | --- | --- |
| `results` | 8 | at most 20 |
| `candidates` | 30 | per list, and reranked |
| `min_similarity` | 0.75 | for a meaning-only match; depends on the embedding model. Memory keeps its own two (`[gateway.memory] min_similarity` and `dedup_similarity`), which were settings already |
| `dimensions` | none | the embedding model's vector size; required once `sesh-embed` is set |
| `query_prefix`, `passage_prefix` | empty | text some embedding models expect before a question and a passage |
| `rerank_ms` | 1500 | then the fused order |
| `passage_chars` | 1200 | with 150 of overlap |

The models are the aliases `sesh-embed` and `sesh-rerank` in
`sesh.toml`, reached on the model channel (specs/026). In stub mode the
stub model answers both.

## Counters (in memory, for status)

Pruned items since start; searches that skipped reranking; passages
waiting for a vector.
