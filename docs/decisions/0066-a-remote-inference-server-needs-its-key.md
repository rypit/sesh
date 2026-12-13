# 0066. An inference server on another machine needs its key

- **Status**: Proposed
- **Date**: 2026-12-13
- **Feature**: specs/068-inference-key
- **Supersedes / Amends**: none

## Context

The threat model (F12) found that the inference server, which sees every
prompt and reply, took requests with no key unless one was set, and the
examples use a LAN address over plain http.

## Decision

1. `sesh up` refuses a server that isn't on this Mac unless sesh.toml
   names its key, and refuses a named key that isn't set.
2. `sesh doctor` (`inference-key`) asks the server for its models without
   the key and warns if it answers.

## Consequences

- A server on another machine has to check a key; one that can't, like
  Ollama, needs a proxy in front of it.
- The key still travels in plain http to a LAN server; https or the
  tailnet is the way to hide it, and isn't required here.
