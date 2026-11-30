# Research: Memory

Sources:
- Mem0's repository (mem0ai/mem0, `server/`, `pyproject.toml`, mem0ai 2.2.1);
- Docker Hub's `mem0/mem0-api-server` tags;
- The agent runtime's source in its image (v0.23.4) (`agent/memory_provider.py`, `plugins/memory/__init__.py`);
- the GitHub container registry's tags for `huggingface/text-embeddings-inference`;
- the Hugging Face Hub entry for `intfloat/multilingual-e5-small`.

All read on 2026-11-28.

## R1. Where memories live: the gateway's database, not Mem0

**Finding (Mem0)**:
- The OSS server (`server/main.py`) is a FastAPI app over the `mem0ai` package.
- It needs pgvector plus an OpenAI-compatible embedder and LLM.
- It keeps its own auth database (SQLAlchemy and Alembic) and a SQLite history.
- Its anonymous telemetry (PostHog) is on by default.
- Docker Hub has only `mem0/mem0-api-server:latest`, last updated September 2025, so there is no maintained release to pin. We would build and maintain a Python image, larger with the `[nlp]` extras the architecture wanted for keyword search.
- With `infer=False` (the architecture's plan), Mem0 adds little beyond a vector index.

**Decision** (the household, 2026-11-28): memories are a table in the gateway's own database.
- The owner always comes from the token, like every other connector.
- Search is hybrid: pgvector cosine similarity plus Postgres full-text (`simple` configuration: no stemming, so it works for any language that spaces its words).
- No new service, network or database login.

**Alternatives**: Mem0 as planned (above); a separate vector database (another adopted service, no gain at household scale).

## R2. Search: reciprocal rank fusion of meaning and words

**Decision**: `recall(query)` runs two queries over the owner's readable memories:
- the 20 nearest by cosine distance with similarity at least `min_similarity` (0.75), keeping only those within `similarity_margin` (0.05) of the best. Measured on 2026-11-28 with the pinned model on the stack test's facts: every paraphrase's right fact ranked first (0.77–0.94), but unrelated text scored 0.68–0.80, so no fixed floor separates them (0.80 dropped right answers at 0.788); the floor cuts clear noise and the margin a weak tail;
- the 20 best by `ts_rank` on a generated `tsvector`.

It fuses them with reciprocal rank fusion (`score = Σ 1/(60 + rank)`) and returns the top `limit` (default 5, at most 20). Without an embedding for the query (the service is down), only the word query runs. Indexes: HNSW on the embedding, GIN on the `tsvector`, and a btree on the owner.

## R3. Updating instead of duplicating

**Decision**: `remember(fact)` first looks for an existing fact of the same owner with identical normalised text, or with cosine similarity of at least 0.92 *and* at least half the words of the shorter fact in common (closeness in meaning alone never merges: E5 scores related but distinct facts highly, and a false merge loses a fact). If one exists, it replaces that fact's text (keeping its id) and reports `updated`; otherwise it inserts. This is what the architecture's "Mem0 is add-only" risk asked for.

## R4. Embeddings: text-embeddings-inference on CPU

**Finding**:
- Hugging Face text-embeddings-inference (TEI) publishes CPU images per architecture: `cpu-1.10.0` (amd64, index digest `sha256:f0a4bb206b9d4877746b5b9f638e138fe683eeb9787c14d541a12c993b562d86`) and `cpu-arm64-1.10.0` (arm64, `sha256:446c683eef5bbbdf1eb9899966b8e198921f671e92ee3fe3d7a5f6d770ea0a26`).
- It serves an OpenAI-compatible `/v1/embeddings` and `/embed`.
- `intfloat/multilingual-e5-small`: BERT, 118M parameters, 384 dimensions, MIT, about 100 languages; the household writes English, and the occasional other language still matches (cross-lingual). `model.safetensors` is 470,641,600 bytes.

**Decision**:
- **Image**: `deploy/embed.Dockerfile` picks the base by `TARGETARCH` from the two pinned digests. It downloads the model files at build time, so the running container never reaches the internet, and the service runs with the local model path.
- **Prefixes**: E5 models expect `query: ` and `passage: ` prefixes; the gateway adds them.
- **Pinning the model**: huggingface.co isn't reachable from the development sandbox, so the first CI build records the model's commit and file SHA-256s. The Dockerfile then pins them (a task).
- **Network**: the container is on one internal pair network, `embed`, with the gateway. It has no edge network and no published port.
- **Stub mode**:
  - the gateway uses the stub's `/v1/embeddings`: deterministic hashed bag-of-words vectors, so word overlap gives similarity;
  - `sesh up` doesn't start the embedding container, so the other stack tests don't carry the image;
  - `memory_stack` runs the real container (`SESH_REAL_EMBED=1`) to check search by meaning (SC-003).

**Pin (T018, 2026-11-28):** the model is pinned to commit
`614241f622f53c4eeff9890bdc4f31cfecc418b3`. CI's first build downloaded the files
from `main` and printed their SHA-256 (the image is 524 MB as
a compressed artifact). They are recorded in `deploy/embed/model.sha256`
and checked on every build, so a changed upstream file fails the build
instead of entering the image. `model.safetensors` is
`1a55775f…c98477` (470,641,600 bytes).

## R5. Automatic recall: a memory provider plugin in the agent runtime

**Finding** (the runtime (v0.23.4), `plugins/memory/__init__.py`):
- **Loading**: memory providers are found in the runtime's plugin folder, with a `MemoryProvider` subclass or a `register_memory_provider` call in `__init__.py`, and activated by `memory.provider`.
- **The interface** (`agent/memory_provider.py`):
  - `name`, `is_available`, `initialize` and `get_tool_schemas` are abstract;
  - `prefetch(query) -> str` returns text added to the turn's context;
  - `sync_turn` and `on_memory_write` mirror writes.

**Decision**:
- **The plugin**: the recall plugin (replaced by the runtime's own recall in specs/019) (Python, inside the untrusted runtime: ADR 0002), mounted read-only at `/opt/data/plugins/sesh_memory`.
- **`prefetch`**:
  - skips trivial messages;
  - calls the gateway's MCP `execute` with `memory.recall({query, limit: 5, includeHousehold: true})`, using the agent's own token from its environment, with a 3-second budget;
  - returns the facts in a block headed as untrusted, agent-written data.
- **The rest**: it offers no tools (`get_tool_schemas` returns `[]`). Saving and forgetting go through `memory.remember` and `memory.forget` in code mode, so they are gated and audited like every other call.
- **The runtime's own memory**: `MEMORY.md`, `USER.md` and the `memory` toolset stay off.
- **To verify in the stack test**: The runtime runs the provider with its built-in memory off. If it doesn't, the configuration turns on the provider alone and the `memory` toolset stays disabled.

## R6. Writing to the Household

**Decision**:
- `remember({fact, household: true})` from a personal agent is gated (ADR 0007): the person sees the fact's text, capped, in the approval.
- The Household agent's own memories are the Household's, so it needs no approval.
- `forget` works only on the caller's own scope. A personal agent can't forget a Household fact; the operator can.

## R7. Recall across stores

**Decision**: nothing is built. The connector's instructions show one `execute` script calling `memory.recall` and `docs.search` together. Scope comes from the token in both, so the stack test checks that Ana's agent gets neither Ben's facts nor his documents (spec US2).

## CI and local results (T018, 2026-11-28)

- All 11 stack tests passed in CI on `19bcdfb`, `memory_stack` among them, with the real model (`SESH_REAL_EMBED=1`). `memory_stack` also passes locally in a cloud session (`scripts/dev-images.sh`, then `make stack-test STACK_TESTS=memory_stack`).
- `memory_stack` found five real faults on the way, all fixed: fact text in the audit log (only lengths are logged now); recall returning the nearest unrelated facts every turn (the floor and margin of R2); a 0.80 floor that dropped right answers (measured, then 0.75 and 0.05); the any-word fallback matching "the" and "is" (words of 4+ letters only); and near-duplicates merging on meaning alone (shared words are required too).
- Unrelated fixes the stack tests forced: Docker's default address pools hold about 30 networks, too few for a stack with agents and browsers (a risk for the household too: architecture risk table); Postgres's health check now uses TCP, so it isn't healthy while first-run setup is still running; SearXNG and Paperless listen on IPv4, since hosts without IPv6 refuse `::`.
- Memory at the end of `memory_stack` (CI, one runtime agent, the real model):

| Container | Memory |
|---|---|
| embed | 1.63 GiB |
| LiteLLM | 0.97 GiB |
| Infisical | 0.78 GiB |
| Open WebUI | 0.71 GiB |
| Paperless | 0.58 GiB |
| The agent runtime (one agent) | 0.27 GiB |
| Postgres | 0.19 GiB |
| SearXNG | 0.10 GiB |
| Gateway, three executors, ntfy, Miniflux, three Redis | about 0.1 GiB together |
| **Total** | **about 5.3 GiB** |

The embedding service is the largest; the model's 8-bit ONNX version would roughly halve it (not done; it would need its own pins).
