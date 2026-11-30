# Contract: the chat relay (extends specs/016 contracts/relay.md)

`POST /agent/{agent}/v1/chat/completions` on the chat listener (`:7003`).

## Request, Open WebUI to runtime

After the owner check (specs/016), unchanged:

- The body must be a JSON object; otherwise `400`, audited, nothing
  reaches the runtime.
- `tools`, `tool_choice`, `functions`, `function_call` and
  `parallel_tool_calls` are removed. Everything else is forwarded as
  sent.

## Reply, runtime to Open WebUI

- **Streamed** (`text/event-stream`): each `data:` JSON chunk is rebuilt
  as the plain reply (data-model.md); a chunk with nothing left is not
  sent. `data: [DONE]` and comment lines pass. `event:`, `id:` and
  `retry:` lines are dropped. Chunk boundaries don't matter: events are
  reassembled before they are rebuilt.
- **Not streamed** (`application/json`): rebuilt the same way, with
  `message` in place of `delta`.
- **Errors** from the runtime (non-2xx): forwarded with the status and
  only `{"error": {"message": <string>}}`.
- **The gateway's own events:** the live browser window (ADR 0014),
  added after the reply is rebuilt, at most once per reply. Nothing else
  is added by this feature.
- **Audit:** one row per kind dropped from a reply (data-model.md), when
  the reply ends.
