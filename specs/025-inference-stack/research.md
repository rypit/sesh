# Research: An inference stack for tests

Tried on 2026-12-01 in Docker, on a 4-core x86 machine without a GPU,
with the router sesh pins (LiteLLM v1.111.0).

## R1. The server

**Finding.** llama.cpp's server (`ghcr.io/ggml-org/llama.cpp:server`,
MIT, images for amd64 and arm64, 1.16 GB) serves one model per process
with an OpenAI-style API: `/v1/chat/completions` (streamed too, tools
with `--jinja`), `/v1/embeddings` with `--embedding`, `/v1/rerank` with
`--reranking`, and images in a chat with `--mmproj`. It runs on the CPU
and reads models in the GGUF format.

**Decision.** One test-only image, `sesh-inference:dev`
(`deploy/inference.Dockerfile`): llama.cpp's server, pinned by digest, with
the models baked in and a small start script that runs one server
process per model, each on its own port. One container, one adopted
component, one kind of server for every job.

**Alternatives.** text-embeddings-inference (today's `embed` image) for
embedding and reranking plus another server for chat: two server kinds
and three images. A server that holds several models in one process
(Infinity): Python, and no chat.

## R2. The models

| Job | Alias | Model (GGUF) | Size | Licence | Port |
| --- | --- | --- | --- | --- | --- |
| chat, and chat with an image | `agent-main`, `sesh-vision` | SmolVLM-256M-Instruct, Q8_0, with its projector | 175 + 104 MB | Apache-2.0 | 8001 |
| embedding | `sesh-embed` | all-MiniLM-L6-v2, Q8_0 (384 numbers) | 25 MB | Apache-2.0 | 8002 |
| reranking | `sesh-rerank` | jina-reranker-v1-tiny-en, Q8_0 | 37 MB | Apache-2.0 | 8003 |

**One model for chat and vision** (the household, 2026-12-01). A
separate 135M text model (SmolLM2) was tried first and dropped: the
vision model answers a plain chat and a chat with tools offered just as
well formed, and a household's own chat model can see too. The two
aliases stay distinct, as they do for a household, so each can be
pointed at a different model. Its chat template ignores offered tools,
so it never emits a tool call; tests accept an answer or a call.

Sources, revisions and hashes are in `deploy/inference/MODELS.md` and
`deploy/inference/models.sha256`.

**Measured.**

- Chat: a short answer in well under a second.
- Embedding: three sentences at once; "the cat sat on the mat" and "a
  feline rested on the rug" at 0.56 cosine, the first and "quarterly
  tax filing deadline" at 0.05.
- Reranking: the passage about the dipstick above the ferry timetable
  for "how do I check the engine oil level?".
- Vision: a 64×64 red-and-blue image described (badly, with "red" in
  it) in about 5 s.
- Memory with all three loaded: about 540 MB of a 1 GB limit. Image:
  1.82 GB as Docker reports it (the server's image is 1.16 GB of that,
  the models 341 MB).

So a vision model fits (spec US6): it is included.

**Limits accepted.** The embedding and reranking models are English
ones; a multilingual stand-in can replace them when specs/027's fixture
set needs it. The chat model answers badly and can't be relied on to
call a tool; tests assert shape only (FR-009).

## R3. The router (FR-017)

**Finding.** With these entries the pinned router carries every call to
the inference stack and back:

| Call | Router route | `litellm_params.model` | `api_base` | `model_info.mode` |
| --- | --- | --- | --- | --- |
| chat, streamed chat, chat with an image | `/v1/chat/completions` | `openai/<name>` | `http://inference:<port>/v1` | (none) |
| embeddings | `/v1/embeddings` | `openai/<name>` | the same | `embedding` |
| rerank | `/v1/rerank` | `hosted_vllm/<name>` | the same | `rerank` |

- **Embeddings:** request `{model, input: [text, …]}`; reply
  `{data: [{embedding: [...]}, …]}`, in order.
- **Rerank:** request `{model, query, documents: [text, …]}`; reply
  `{results: [{index, relevance_score}, …]}`, best first. The
  `jina_ai/`, `infinity/`, `cohere/` and `huggingface/` prefixes also
  worked; `hosted_vllm/` is the one meant for a self-hosted
  OpenAI-style server.

This answers specs/027 research R4's open question: the router carries
a rerank call to an OpenAI-style inference server, and no fallback is
needed for llama.cpp. Other servers a household might use (oMLX,
Ollama, vLLM) are for the operator to check with specs/027's command.

## R4. Choosing the stub or the inference stack, alias by alias

**Finding.** `render.rs` writes one router entry per alias in
`sesh.toml`, all to one inference address; in stub mode that is the
stub. Client keys are limited to those aliases.

**Decision.** `SESH_INFERENCE_STACK`, read by `sesh up` in stub mode only: a
comma-separated list of the aliases the inference stack serves
(`agent-main`, `sesh-embed`, `sesh-rerank`, `sesh-vision`), or `all`.

- Unset: nothing changes (FR-007).
- Set: `compose.inference.yaml` is added (the `inference` service on its own
  internal network with the router only), and the router's file gets a
  entry for each listed alias, pointing at the inference stack: replacing the stub's entry for
  `agent-main`, and adding the three others, which `sesh.toml` doesn't
  name yet.
- The three added aliases are in no client key (Open WebUI's, the
  eval's, an agent runtime's): only the router's own master key reaches
  them, which the tests hold. specs/026 gives the gateway its key.
- With `SESH_STUB_STRICT=1`, or outside stub mode, `SESH_INFERENCE_STACK` is
  refused with an error: the strict stack is the household's shape
  (FR-011).
- An alias that isn't one of the four is refused.

## R5. Keeping it out of a household

- `deploy/compose.yaml` names nothing of it; a unit test and a
  `make check` target (`no-inference-stack-in-production`) fail if it does.
- `layout.rs` gets the `inference` network as test-only, so `sesh doctor`'s
  `network-layout` and `network_stack`'s rules know it; without
  `SESH_INFERENCE_STACK` the layout is exactly today's.
- The container: read-only, all capabilities dropped, no new
  privileges, 1 GB of memory, on one internal network, no ports
  published.
- `production_stack` asserts no `inference` container exists.

## R6. Pinned and offline (FR-014)

As `deploy/embed.Dockerfile` does: a first stage downloads each model
file at a fixed revision and checks `models.sha256`; the build fails on
a mismatch. The final image has no downloader and the container has no
route out.

## R7. Caps (FR-013)

| Cap | Limit | Now | Checked by |
| --- | --- | --- | --- |
| image size | 2 GB | 1.82 GB | `inference_stack` (the image's size) |
| memory | 3 GB | 1 GB limit, about 540 MB used | a unit test on the overlay's `mem_limit` |
| CI time | 5 minutes | to measure | `inference_stack` fails past it; the image is cached like `embed`'s |

## R8. Tests

- **Unit (CLI):** the router file with and without `SESH_INFERENCE_STACK`;
  refusals (strict, not stub, unknown alias); the overlay written only
  when asked; nothing of it in `compose.yaml`; the memory cap; layout.
- **`inference_stack`:** first a stack without `SESH_INFERENCE_STACK` (no
  container); then with `SESH_INFERENCE_STACK=all`: the four calls through the
  router, each repeated 20 times with the same result for embeddings
  and rerank (FR-019); streamed chat; chat with tools offered; one
  agent turn through a runtime; no route out of the container; the
  size and time caps.
- **`production_stack`:** no inference stack container.

FR-019's "20 times in a row" is met inside one CI run by repeating the
checks 20 times, and again by every later run.
