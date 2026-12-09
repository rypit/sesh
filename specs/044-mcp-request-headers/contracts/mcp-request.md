# Contract: a request to a hosted MCP server

What `cx.mcp` and `cx.mcp_tools` (`core/mcp_out.rs`) send. It replaces
the "Request headers" row of specs/039's
`contracts/google-calendar-tools.md` "The server"; the rest of that
table stands. Observed against Google's servers on 2026-12-08.

| | `tools/call` | `tools/list` |
| --- | --- | --- |
| `Authorization` | `Bearer <access token>` | none |
| `Content-Type` | `application/json` | the same |
| `Accept` | `application/json, text/event-stream` | the same |
| `Accept-Language` | `en` | the same |
| `MCP-Protocol-Version` | `2026-07-28` | the same |
| `Mcp-Method` | `tools/call` | `tools/list` |
| `Mcp-Name` | the tool, as `params.name` | none |
| `params._meta` | protocol version, client info, client capabilities | the same |

A server that finds a header missing or different from the body
answers HTTP 400 with JSON-RPC error `-32020` ("Header mismatch"),
before it looks at the token. The gateway reads that as any JSON-RPC
error: "<service> refused the call; nothing was done."
