# Research: Personal agents in the chat

All findings were checked against Open WebUI v0.13.5 (the pinned image) in a live stack, with an admin and two users, ana and ben.

## R1. Per-model visibility in Open WebUI

**Decision**:
- Set `BYPASS_MODEL_ACCESS_CONTROL: "False"` and `BYPASS_ADMIN_ACCESS_CONTROL: "False"` in `deploy/compose.yaml`.
- After Open WebUI is up, `sesh up` sets each model's access grants through `POST /api/v1/models/model/access/update` with `{id, access_grants}`, signed in as the admin.

| Model | Grants |
|---|---|
| `agent-main` | `[{"principal_type": "user", "principal_id": "*", "permission": "read"}]` (everyone) |
| a Household agent (deferred, today's behaviour) | everyone, as above |
| a personal agent whose owner is linked and found | `[{"principal_type": "user", "principal_id": "<owner's account id>", "permission": "read"}]` |
| a personal agent whose owner has no account | `[]` (nobody) |

**Findings**:
- `BYPASS_MODEL_ACCESS_CONTROL=True` (today's setting) shows every model to everyone. With `False`, a model with no grants is hidden from users: fail closed for a new agent until `sesh up` grants it.
- v0.13.5 keeps grants in an `access_grant` table. The older `access_control` field on `/models/create` is accepted and ignored. `/model/access/update` replaces a model's grants, and creates the model's entry if the model came from a connection and has none yet.
- `principal_id: "*"` with `principal_type: "user"` is the public grant.
- Measured: after granting `house` to ana and `agent-main` to everyone, ana's `GET /api/models` listed `agent-main, house`; ben's listed `agent-main`.
- The admin bypasses grants unless `BYPASS_ADMIN_ACCESS_CONTROL=False`. With it, the admin's list follows the grants too, so it doesn't show other people's agents. The relay's check is still what stops the admin (R3).
- Open WebUI shows a connection's model under the id its `/v1/models` returns, which for a Hermes runtime is the agent's name (`house` above). `sesh up` grants by that id; the stack test checks it.

**Alternatives considered**:
- **Groups per user:** one more object per user, with nothing gained over a user grant.
- **Separate connections per user:** Open WebUI's connections are global, not per user.
- **Model list only, no relay check:** the list is a convenience. A crafted request names any model, so the relay is the boundary (spec edge cases).

## R2. Linking a household user to an Open WebUI account

**Decision**:
- `users.toml` gains two optional fields on each user: `email`, set by the operator, and `webui_id`, written by `sesh up`. Older files load unchanged.
- `sesh user add <name> --email <e>` and `sesh user link <name> --email <e>` set the email and clear `webui_id`. `sesh user unlink <name>` clears both.
- `sesh up` lists Open WebUI's users (`GET /api/v1/users/`, admin) and sets each linked user's `webui_id` to the account with that email (matched case-insensitively), or clears it when none matches. It writes `users.toml` only when something changed.
- **Validation in `UsersFile`:**
  - emails are lower-cased and trimmed, with one `@`;
  - one email per user;
  - an id belongs to at most one user;
  - `webui_id` needs an `email`.

**Rationale**:
- The gateway already reloads `users.toml` when it changes, and an unreadable file yields no users (fail closed). So the mapping reaches the gateway with no new file, mount or route (FR-002).
- The email is the operator's stable handle. The account id is what the signed header carries, so a rename doesn't matter and a recreated account needs a fresh `sesh up`. Until then the old id simply matches no one.

**Alternatives considered**:
- **sesh creates the Open WebUI accounts:** it would handle passwords. Accounts stay Open WebUI's (spec assumptions).
- **Link by Open WebUI user name:** names change and aren't unique.
- **The gateway asks Open WebUI itself:** it would need Open WebUI's admin login and a new route from the gateway. The CLI already reaches Open WebUI only through `webui.rs` (014 R5).

## R3. The relay's owner check

**Decision**: in `relay.rs` `chat()`, before forwarding:

1. Look up the agent. If it is unknown or has no runtime: 404, as today.
2. **A Household agent:** unchanged (FR-005).
3. **A personal agent:**
   - verify `X-OpenWebUI-User-Jwt` (as today);
   - find the user whose `webui_id` equals its `sub`;
   - forward only if that user is the agent's owner.

   Otherwise answer `403` with `{"error": "this agent belongs to someone else"}`, write one audit row, and forward nothing.
4. **The live view** (`browser.live.issue`) is issued as today, now only on a forwarded personal chat, so its user is the owner.

A pure `fn chat_access(agent, verified_sub, users) -> Access` holds the rule, so the unit tests cover every case without a server: missing, forged or expired header; another user's id; the admin's id; an unlinked owner; a stale id.

**The audit row:**
- `agent`: the agent;
- `connector`: `chat`;
- `method`: `relay`;
- `outcome`: `refused`;
- `reason`: one of `no verified user`, `not linked`, `not the owner (<user or "unknown account">)`.

It holds no content. The Open WebUI account id is not written; the household user name is written when the id maps to one.

**`/v1/models` stays open.** It returns only the runtime's model name, and Open WebUI calls it without a user header.

**Rationale**: the relay is the only route from Open WebUI to a runtime (ADR 0014), so one check there covers every client of Open WebUI's API.

## R4. Removing the personal-runtime guard, and requiring `--owner`

**Decision**:
- Delete `personal_runtime_guard` and its two call sites (`agent::add`, `up` preflight).
- `sesh agent add` gets `--owner` as a required clap argument. Without it, the CLI fails, listing the users: "agents are personal: pass --owner <user> (users: ana, ben; add one with `sesh user add <name>`)".
- `--owner household` stays accepted. The eval's own agent and the stack fixtures use it.
- Every test and doc that adds an agent passes `--owner`.

## R5. The doctor check

**Decision**: a new `webui-links` check, which:
- signs in to Open WebUI as the admin and lists its users;
- **warns** for each user who owns an agent with a runtime and has no `email` ("link ana: `sesh user link ana --email …`");
- **warns** for each linked email with no account ("create ana@… in Open WebUI, then `sesh up`");
- **warns** for each user whose `webui_id` differs from the live account's ("run `sesh up`");
- **passes** otherwise;
- **is skipped** when no agent has a runtime.

A refused Open WebUI sign-in fails the check, as the secret-store check does.

## R6. Where the sync runs in `sesh up`

**Decision**: right after `compose.up(["open-webui"])` (`up/mod.rs`), `webui::sync(http, base, admin, users, agents)`:

1. signs in;
2. resolves the links;
3. saves `users.toml` if it changed;
4. sets the grants for `agent-main` and each runtime agent.

A failure stops `sesh up` with the reason and no value. The gateway starts before Open WebUI, so a personal chat is refused until the link is written: fail closed.

**Stale entries:** an entry for a removed agent keeps its grants, which is harmless, since the relay answers 404 for an unknown agent.

## R7. Stack test

**Decision**: extend `agent_stack`, rather than adding a CI job:
- two users, ana and ben, each linked;
- their Open WebUI accounts are made by the test through Open WebUI's admin API (the harness only, as an operator would do in Open WebUI);
- each gets a personal agent with a runtime.

**Checks:**
- each model list is that person's agent plus `agent-main`, and the admin's list shows neither person's agent;
- each person chats with their own agent;
- ben naming ana's agent gets 403;
- the admin naming ana's agent gets 403;
- the stub saw no request from either refusal;
- the audit log has both refusals and no content;
- unlinking ana and running `sesh up` hides her agent from her and refuses her chat;
- the existing Household agent's chat (`RT_AGENT`) still works for the admin.

The live view's owner binding follows from `chat_access`, which a unit test covers. `browser_stack` keeps its Household agent, with `--owner household` added. Every other stack test that adds an agent adds `--owner household` and is otherwise unchanged (SC-004).

## R8. ADR

ADR 0022 "Personal agents in the chat" records:
- the relay's owner check, as the gateway's scoping rule for chat;
- links by email, resolved to account ids by `sesh up`;
- Open WebUI's grants as a convenience, not the boundary;
- Household agents deferred.

015's standing-rules ADR becomes 0023.
