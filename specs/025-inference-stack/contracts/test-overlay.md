# Contract: the inference stack in the test stack

## `SESH_INFERENCE_STACK`

Read by `sesh up`, in stub mode only.

| Value | Effect |
| --- | --- |
| unset or empty | the stub serves every alias; no inference stack container (today's behaviour) |
| `all` | the four aliases below are served by the inference stack |
| a comma-separated list | those aliases only |

Refused, with an error and nothing started: outside stub mode;
with `SESH_STUB_STRICT=1`; a name that isn't one of the four.

## Aliases

| Alias | Job | Router route |
| --- | --- | --- |
| `agent-main` | chat | `/v1/chat/completions` |
| `sesh-embed` | embeddings | `/v1/embeddings` |
| `sesh-rerank` | rerank | `/v1/rerank` |
| `sesh-vision` | chat with an image (the same model as `agent-main`) | `/v1/chat/completions` |

`sesh-embed`, `sesh-rerank` and `sesh-vision` exist only when asked for,
and no client key includes them.

## The service

`inference`, image `sesh-inference:dev` (`make images IMAGES=inference`), in
`compose.inference.yaml` only: network `inference` (internal; members `inference`
and `litellm`), ports 8001 to 8003 inside that network, read-only, 1 GB.

## What a test may assert

- embeddings and rerank: sizes, order, exact repeatability;
- chat and vision: a non-empty, well-formed reply in time. Never the
  wording, and never whether a tool was called.
