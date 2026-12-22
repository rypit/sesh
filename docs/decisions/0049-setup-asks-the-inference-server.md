# 0049. A guided setup, which asks the inference server what it can say

- **Status**: Proposed
- **Date**: 2026-12-12
- **Feature**: specs/048-guided-setup
- **Supersedes / Amends**: ADR 0035 d5 (the vector size is measured, and a context limit the server reports is offered, at `sesh setup`; `sesh init` is as it was)
- **Amended by**: ADR 0103 (`sesh setup` shows the install profiles and takes one)

## Context

A first chat takes five commands, the first with eight flags (ADR
0035). Each flag is a fact the operator fetches from somewhere else:
the models' names on their server, a vector size, three context
limits. ADR 0035 d5 had the operator say all of them because "the
OpenAI-compatible API reports neither a context limit nor a vector
size, and what servers add beside it differs from one to the next".

Two of those are not quite so. The API lists the server's models
(`GET /models`), and an embedding's length is the vector size, by
the API's own shape. Only the context limit has no standard place.

Until now the CLI never reached the inference server: only the router
did, and the CLI asked the router.

## Decision

1. **`sesh setup` is the guided way to an install**: it checks
   prerequisites, asks what is missing, shows the plan, and on the
   operator's yes does what `sesh init`, `sesh user add`, `sesh agent
   add`, `sesh up` and `sesh doctor` do, by calling what they call. It
   holds no rule about what a valid install is, and nothing is written
   before the yes.
2. **The CLI reaches the inference server, at setup only, from one
   module** (`crates/sesh-cli/src/setup/probe.rs`), and only by the
   OpenAI-compatible API: the model list and one embedding of a fixed
   word. No engine's own endpoint is called (principle IX). What it
   sends is the word `sesh`; nothing of the household's.
3. **The vector size is measured**, at setup. The operator may still
   type it when the embedding can't be made.
4. **A context limit stays the operator's answer.** Where the model
   list carries one under a field setup knows (`max_model_len`,
   `context_length`, `context_window`, `max_context_length`), it is
   the answer offered on Enter; the operator can type another. A
   field that describes training rather than serving (llama.cpp's
   `meta.n_ctx_train`) is not read. With no figure, the operator
   types one, as before.
5. **What the server says is text from outside** (principle VI): a
   model's id is shown as a choice and written as an alias's model;
   an id with control characters, or longer than 200 bytes, is not
   listed. Nothing the server says is read as a setting other than
   the two figures above, each bounded as `sesh.toml` bounds it.
6. **A key is named, never typed.** A server that wants one is given
   the name of an environment variable (`[inference] api_key_env`, as
   before); setup reads the value from the environment for its own two
   requests and writes only the name.
7. **This machine's address is translated.** The CLI runs on the
   host and the router in a container: an address on `localhost` is
   asked as typed and written as `host.docker.internal`, and the other
   way about.
8. **`sesh init` is unchanged**: every setting a flag, nothing looked
   up (ADR 0035 d2). It is the way for a script and the stack tests.

## Consequences

- One command, no flag, from a built checkout to a chat.
- The CLI has a new way out, to a server the operator names, used
  only while they sit at the questions. The architecture's
  inference row says so.
- The first person's email is the Open WebUI admin's when setup makes
  the install: one account for a first try.
- A wrong context limit offered by a server is the operator's to
  catch; it is shown with where it came from. The model's own error
  and `sesh doctor`'s `model-channel` check are as before.
- No principle changes. The component map is unchanged: the
  OpenAI-compatible API is the inference interface, not a component's
  own, and stays out of it.

## Alternatives considered

- **Look the limits up per engine** (Ollama's `/api/show`, llama.cpp's
  `/props`): exact where it works, and a dependency on engines that
  principle IX rules out.
- **A table of known models' limits in sesh**: stale the day it is
  written, and wrong for a server started with a smaller window.
- **Make `sesh init` interactive**: init is what scripts and tests
  call; it should never wait for an answer.
- **A terminal UI library**: a dependency in the trusted plane for
  arrow keys. Lines work over SSH and in a pipe.
