# Spec: Open WebUI's door to the router

- **Feature**: 085-router-gate
- **Date**: 2026-12-15
- **Issue**: #199 ([rypit/sesh#199](https://github.com/rypit/sesh/issues/199)),
  a follow-up of the threat model (#162, F23)
- **Decision**: ADR 0081 (Open WebUI reaches LiteLLM only through a
  gate that refuses media named by address)
- **Builds on**: specs/073 (LiteLLM fetches no image by URL; one way out
  per service), specs/054 (forwarders)

## Why

Open WebUI's own model, `agent-main`, goes from Open WebUI to LiteLLM
directly, not through the chat relay. LiteLLM fetches no image by URL
since specs/073, but it passes a message's `image_url` on, and an
inference server that fetches pictures itself (vLLM, llama.cpp) would
reach that address: a way out that skips the gateway. Open WebUI turns
pictures into `data:` URLs, but when it can't fetch an address, which
it never can (it has no way out), it sends the address on as it was.

## What the operator sees

1. Nothing, for pictures a person attaches: they go inline, as before.
2. A request naming a picture, sound, video or file by its address gets
   a 400 from the router, and nothing reaches the inference server.

## Requirements

- FR-001 `sesh-gateway gate <port> <host:port>` reads each request's
  body (at most 64 MiB) and refuses, before sending anything on:
  - 400, a JSON body with a media part named by anything but a `data:`
    URL anywhere in it: `image_url`, `video_url`, `audio_url` or
    `file_url` (a string, or an object's `url`), or a
    `{"type": "url", "url": ...}` source; the address isn't echoed;
  - 415, a body that isn't JSON; 400, a request other than GET or HEAD
    with no body.
- FR-002 Anything else goes to the one `host:port`, with only the
  `Authorization`, `Content-Type` and `Accept` headers, no redirects
  followed and no proxy; the answer's status, type and cache control
  come back, the body streamed as it came.
- FR-003 `router-gate` runs the gate in the gateway's image, hardened as
  a forwarder, on `models` (with Open WebUI) and `router-gate` (with
  LiteLLM); Open WebUI's model source is `http://router-gate:8080/v1`
  and it shares no network with LiteLLM.
- FR-004 The strict stack: Open WebUI can't reach `litellm:4000`, and
  the gate answers 400 to a picture by its address.

## Out of scope

- The runtimes' and the gateway's own routes to LiteLLM: the relay keeps
  only text for an agent with a runtime, and the gateway's model channel
  builds its own `data:` parts.
- The router's loopback port (`router-port`): the host's own callers.
