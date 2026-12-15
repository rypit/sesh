# Contract: an agent runtime

What any agent runtime sesh runs must offer and must not do (spec
FR-001 to FR-005). The tests check this contract, not a runtime's
internals; a later runtime meets the same one.

## Interface (from the chat relay only)

Reached only on `runtime-<agent>:8642`, from the gateway's chat relay
(specs/010, ADR 0014). Every request but `/health` needs
`Authorization: Bearer <the agent's API key>`; otherwise `401`.

| Request | Answer |
|---|---|
| `GET /health` | `200 ok` once the runtime can serve |
| `GET /v1/models` | `{"object": "list", "data": [{"id": "<agent>", "object": "model"}]}` |
| `POST /v1/chat/completions` with `stream: true` | `text/event-stream` of `chat.completion.chunk` events (`delta.role`, `delta.content`, `delta.reasoning_content`, `finish_reason`), then `data: [DONE]` |
| `POST /v1/chat/completions` otherwise | one `chat.completion` with `message.role` and `message.content` |
| a model or gateway failure | streamed: one chunk with `{"error": {"message": ...}}` then `[DONE]`; otherwise `502` with the same body |

The gateway names the turn's run in the header `x-sesh-run` (its id);
the runtime sends it back unchanged in the `_meta` of each of the turn's
tool calls (`{"sesh/run": "<id>"}`), so a call is counted in its own run
and refused once that run has ended (ADR 0078, specs/081).

The request's `messages` are the whole conversation (stateless, FR-020).
Its `model` is ignored: the runtime always calls the router's alias.
Anything else the runtime puts in a reply is dropped by the relay
(specs/018).

## Limits

- **Tools:** exactly the gateway's MCP tools, with the agent's token. No
  other tool, built in or added.
- **Models:** only through the model router, by alias, with the agent's
  aliases-only key.
- **Way out:** only the gateway's agent port and the router: refused
  inside the runtime, and absent from the network.
- **Credentials:** never readable by the code that handles model output,
  never on disk, never in a log.
- **Turn:** at most 10 tool steps; an unknown or malformed tool call
  runs nothing.
- **Elicitation:** URL mode only; no answer is a person's decision.
- **Memory:** recalled facts reach the model only inside the untrusted
  block (data-model.md).
