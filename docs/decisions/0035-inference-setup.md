# 0035. The whole inference configuration is required at setup, with a context limit per model

- **Status**: Accepted
- **Date**: 2026-12-01
- **Feature**: specs/029-inference-setup
- **Supersedes / Amends**: ADR 0034 (an install without an embedding and a reranking model no longer starts, instead of running on phrases and words); ADR 0033 (the channel keeps each call within its model's limit)

## Context

Since ADR 0034 sesh needs three models from the household's inference
server, not one. An install that named only the chat model started
anyway: search and memory's recall matched phrases and words only, and
`sesh doctor` warned. A warning is easy to miss for months.

sesh also knew nothing of how much a model takes. The gateway's own
calls were bounded only by sizes written into each purpose; a model
with a smaller window answers with an error or cuts the content without
saying. Files (specs/028) will send whole documents this way.

## Decision

1. **A real install's inference configuration is whole or it isn't an
   install.** Whole means: `agent-main`, `sesh-embed` and `sesh-rerank`
   under `[aliases]`; the embedding model's vector size
   (`[gateway.search] dimensions`); and a context limit, in tokens, for
   each of the three and for any other chat alias under `[context]`
   (and for `sesh-vision` when the
   operator names a model of its own for it; otherwise it follows
   `agent-main`).
2. **One list, three places.** `Config::missing_inference` says what is
   lacking. `sesh init` takes each setting as a flag and writes nothing
   when the result would be incomplete. `sesh up` refuses an incomplete
   install before it starts, stops or writes anything, and prints the
   lines to add. `sesh doctor`'s `inference-setup` check fails with the
   same list.
3. **Only starting the stack is refused.** `backup`, `restore`,
   `doctor`, `audit`, `secret` and the rest load an incomplete
   `sesh.toml` as before, so an upgraded install can still be backed up
   and inspected.
4. **Stub mode asks for nothing.** The stub's stand-ins, and the
   test-only inference stack's models, get their limits from sesh.
5. **A context limit is a setting beside the alias**, like the vector
   size: a fact about the model that the operator reads from its card.
   sesh doesn't look it up: the OpenAI-compatible API reports neither
   a context limit nor a vector size, and what servers add beside it
   differs from one to the next. The operator says both (decided by the
   household, 2026-12-01).
6. **The gateway gets every alias's limit** in its settings, from
   `sesh up`, and the model channel applies it with an estimate of one
   token for every three bytes, which over-counts for most languages:
   - a text call whose instructions, content and images can't fit with
     room for a reply fails as "too long" before it is sent, and is
     audited as such;
   - a text call's reply budget is at most what is left of the window;
   - a text to embed, or a passage to score, is cut at a character
     boundary to what the model takes; a question that alone exceeds
     the limit fails the call.
   With no limit known (a gateway run without `sesh up`), calls are
   sent as before.

## Consequences

- **Upgrading needs an edit.** An install from before this feature
  doesn't start until its `sesh.toml` names the two models, the vector
  size and the three limits. `sesh up` prints the lines; nothing is
  changed until they are there.
- No install runs without meaning search and reranking, so ADR 0034's
  "degrades and says so" now covers only a model that is down or slow,
  not one that was never set.
- A limit set larger than the server really has still fails at the
  model, as before; `sesh doctor`'s `model-channel` shows whether each
  alias answers.
- The estimate may cut a little early for English and a little late for
  scripts with few bytes a token; it never asks a model to count.
- The agent runtime's own turns aren't shortened by this. The gateway
  holds `agent-main`'s limit for features that will need it (files).

## Alternatives considered

- **Start anyway and fail `sesh doctor`**: the stack would still run
  half-configured until someone looked.
- **Ask the inference server for each model's limit**: there is no one
  way to ask; llama.cpp, Ollama, vLLM and oMLX each differ, and some
  don't say.
- **Count tokens exactly with the model's tokenizer**: a tokenizer per
  model in the trusted plane, or a call to the server before every
  call.
- **Refuse a too-long text to embed instead of cutting it**: a long
  passage would then have no vector at all; its start is what the model
  would have used.
