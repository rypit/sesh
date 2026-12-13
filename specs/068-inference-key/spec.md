# Spec: An inference server on another machine needs its key

- **Feature**: 068-inference-key
- **Date**: 2026-12-13
- **Threat model**: finding F12
- **Decision**: ADR 0066

## Why

Every prompt and reply goes to the inference server. sesh sent a key only
when `inference.api_key_env` named one, and nothing asked for one, so a
server on another machine could take requests from anyone on the LAN or
tailnet. A key named but not set in the shell went out as `none`, with
no warning.

## What changes

- `sesh up` refuses, before anything starts, when:
  - `inference.base_url` isn't on this Mac (loopback, `localhost` or
    `host.docker.internal`) and sesh.toml names no key; or
  - `inference.api_key_env` names a variable that isn't set in the shell.
  The stub server is exempt.
- `sesh doctor` has a new check, `inference-key`. It fails on the first
  case above. With a key named, it asks the server for its models with no
  key, and warns if the server answers instead of refusing (401 or 403),
  or can't be asked.

## Requirements

- FR-001 sesh never sends prompts to a server on another machine that it
  holds no key for.
- FR-002 A named key that isn't set stops `sesh up` instead of going out
  as `none`.
- FR-003 `sesh doctor` says when the server takes requests without its key.

## Kept, and why

- A server on this Mac may run without a key: only this Mac reaches its
  loopback. (On Docker Desktop, containers reach it too through
  `host.docker.internal`; see specs/067.)
- Ollama has no API key of its own: an Ollama server on another machine
  now needs a proxy in front of it that checks one.

## Not checked here

A real inference server: the unit tests use a fake one.
