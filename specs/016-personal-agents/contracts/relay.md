# Contract: the chat relay's owner check (extends ADR 0014)

`POST /agent/{agent}/v1/chat/completions` on the chat listener (`:7003`, `chat` network only):

| Case | Status | Body | Forwarded | Audited |
|---|---|---|---|---|
| Unknown agent, or no runtime | 404 | — | no | no |
| Household agent | as the runtime answers | as today | yes | no (as today) |
| Personal agent, header verifies, `sub` maps to the owner | as the runtime answers | as today, plus the live view embed when the browser is used | yes | no |
| Personal agent, anything else | 403 | `{"error": "this agent belongs to someone else"}` | **no** | yes: one `refused` row (data-model.md) |

**Checks:**
- **The header** is `X-OpenWebUI-User-Jwt`: HS256, signed with `SESH_WEBUI_JWT_SECRET`, with a current `exp` (unchanged `verify_user`).
- **The mapping** is read from `users.toml` on each request, through `Users`, which reloads on change and fails closed.
- **Unchanged:** `GET /agent/{agent}/v1/models` and `/health`.
- **The live view grant** is issued only on a forwarded chat. For a personal agent its user is therefore the owner's Open WebUI account (FR-004).
