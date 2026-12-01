# Contract: the channel, for the gateway's features and the operator

## For features (inside the gateway)

```text
channel.call(purpose, owner, content) -> Result<Reply, Failure>
```

| | |
| --- | --- |
| `purpose` | a registered purpose (a `static`); never a string from outside |
| `owner` | the one person the content belongs to |
| `content` | text, images, or (for scores) a question and passages |
| `Reply` | `Text(Untrusted, cut)`, `Vectors`, or `Scores` (one per passage, in the order given) |
| `Failure` | `NotConfigured`, `Refused(why)`, `Busy`, `Unavailable`, `BadReply`; no content in any |

No connector method, MCP tool or page calls it with a purpose or
instructions from outside (FR-010).

## To the router

| Kind | Route | Body |
| --- | --- | --- |
| text | `POST /v1/chat/completions` | `{model, messages: [system: instructions, user: data line + content (+ images)], temperature: 0, max_tokens, user}`; never `tools` |
| vectors | `POST /v1/embeddings` | `{model, input, user}` |
| scores | `POST /v1/rerank` | `{model, query, documents}` |

Headers on each: `Authorization: Bearer <the gateway's key>`,
`X-Sesh-Channel: 1`, `X-Sesh-Purpose`, `X-Sesh-Purpose-Version`,
`X-Sesh-Owner`.

## Aliases

| Alias | For | Default |
| --- | --- | --- |
| `sesh-vision` | purposes that read text and images | the model of `agent-main` |
| `sesh-embed` | vectors | none: set by the operator |
| `sesh-rerank` | scores | none: set by the operator |

The gateway's key reaches only these. Every other key reaches only the
other aliases.

## Settings and secrets

`[gateway.channel] concurrency = 1` (1 to 8). Secret
`GATEWAY_ROUTER_KEY` (a router key; reader: the gateway).

## The operator

- `GET /admin/model/check` → `{"checks": [{"purpose", "alias", "ok", "ms", "reason"?}]}`.
- `sesh doctor`: `model-channel`.
- `sesh audit --connector model`: one row per call; no content.
