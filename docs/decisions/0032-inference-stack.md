# 0032. Tests get an inference stack of their own, which never ships

- **Status**: Accepted
- **Date**: 2026-12-01
- **Feature**: specs/025-inference-stack
- **Supersedes / Amends**: none (it adds a test-only component beside the stub model server)

## Context

Every stack test and `sesh eval` run in CI talks to the stub model
server, which plays scripted answers. That is right for exact
behaviour, and it proves nothing about real inference: that the alias
router carries a chat, an embeddings call or a rerank call to an
inference server and back in the shape sesh expects, or that real
vectors and scores behave.

The next features rest on real inference: embedding and reranking move
to the inference layer behind aliases (specs/027), the gateway gets a
channel of its own to models (specs/026), and files are read by a model
(specs/028). A household's inference server runs on its own hardware
and can't be in CI (#70).

## Decision

1. **A test-only image, `sesh-inference:dev`**: llama.cpp's server, pinned by
   digest, with three tiny public models baked in, each pinned by
   revision and file hash (`deploy/inference/MODELS.md`): a chat model that
   also takes images, an embedding model and a reranking model. One
   server process per model, each on its own port. Nothing is downloaded when tests run.
2. **It stands where a household's inference server stands**, behind the
   router, and is reached only by alias: `agent-main`, `sesh-embed`,
   `sesh-rerank`, `sesh-vision`. Chat and vision are two aliases for one
   model, as they can be in a household whose chat model can see: the
   aliases stay distinct so each can be pointed elsewhere.
3. **`SESH_INFERENCE_STACK` chooses, alias by alias**, in stub mode only: unset,
   the stub serves everything, as before; set, the listed aliases are
   served by the inference stack. The three aliases `sesh.toml` doesn't name
   are added to the router's file and to no client key.
4. **It sits beside the stub.** Scripted conversations, the eval
   suite's scripts and the fakes of outside services stay on the stub.
   A test against the tiny chat or vision model asserts only that a
   well-formed reply came in time; embeddings and rerank results may be
   compared exactly.
5. **It never ships.** Only `deploy/compose.inference.yaml` names it; `sesh
   up` refuses `SESH_INFERENCE_STACK` outside stub mode and with
   `SESH_STUB_STRICT=1`. Its container holds no secret, is on one
   internal network with the router only, and has no route out.
6. **Caps**: 2 GB of image (2.2 GB since ADR 0034 made the embedding
   model a multilingual one), 3 GB of memory, 5 minutes of CI time for
   its own checks, each checked.

## Alternatives

- **Keep made-up vectors and scripted text only.** Cheapest; leaves the
  router's shapes and everything about meaning untested until a
  household runs it.
- **text-embeddings-inference for embedding and reranking, another
  server for chat.** Two kinds of server and three images.
- **A larger chat model that follows scripts.** Not tiny, and still not
  exact; the stub is the right tool for exact behaviour.

## Consequences

- CI can now show a rerank call through the pinned router (it works,
  with the `hosted_vllm/` provider prefix; specs/025 research R3).
- A new image to build and cache in CI, and one more stack job.
- The tiny embedding and reranking models are English ones and small;
  they prove mechanisms and a floor, not a household's quality, which
  stays the reference machine's job (#70).
- A model or server upgrade is a change to a pin and its hash, checked
  by `inference_stack`.
