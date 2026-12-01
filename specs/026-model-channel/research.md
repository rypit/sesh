# Research: The gateway's model channel

Read on 2026-12-01 against `main` after specs/025.

## R1. How the gateway reaches the router

**Finding.** The gateway is on no network with the router and holds no
router key. Client keys (Open WebUI's, the eval's, each agent
runtime's) are made by `sesh up` with the router's admin API and are
limited to "the aliases": every key in `sesh.toml`'s `[aliases]`. The
router's file has one entry per alias (`render.rs`).

**Decision.**

- A new internal pair network, `gateway-model`, with the gateway and
  the router only (`layout.rs`; the generated per-agent `-model`
  networks are the precedent).
- A new secret, `GATEWAY_ROUTER_KEY`: a router key made by `sesh up`,
  limited to the channel's aliases, given to the gateway as
  `SESH_CHANNEL_KEY`. It has a row in `SECRETS` (a router key: rotated by
  making a new one and deleting the old) and is never printed.
- `model.rs` in the gateway is the only code that reads the key or
  calls the router. The component map gains "the alias router (models)"
  with that one module.

## R2. Whose aliases are whose

**Decision.** An alias whose name starts with `sesh-` is the
gateway's; every other alias is a chat alias.

- Client keys (Open WebUI, the eval, agent runtimes) are limited to the
  chat aliases; the gateway's key to the `sesh-` aliases. So no other
  key reaches a purpose's alias, and the gateway's key reaches no chat
  alias (FR-009), enforced by the router.
- `sesh-vision` is the shared default for purposes that read text and
  images (the spec's "one shared default alias"). When `sesh.toml`
  doesn't name it, `sesh up` renders it to the same model as
  `agent-main`, so the channel works on a fresh install whose chat
  model can see.
- `sesh-embed` and `sesh-rerank` exist only when the operator names
  them (specs/027 uses them). Their router entries get what specs/025
  found: mode `embedding`; mode `rerank` with the `hosted_vllm/`
  provider prefix.
- A `sesh-` alias the channel has no use for is refused by `sesh.toml`'s
  validation, so a typo isn't a silent extra model.

## R3. Purposes

**Decision.** A purpose is a `static` in the gateway's code
(`model.rs`): name, version, kind (text, vectors or scores),
instructions (text purposes only), whether it takes images, limits
(content bytes, images, reply bytes, seconds), immediate or background,
and which alias it uses. A registry lists them; a test fails if two
share a name.

This feature registers the self-checks only, one per kind, each with
content of sesh's own:

| Purpose | Kind | Alias | Checks |
| --- | --- | --- | --- |
| `check-text` | text, with an image | `sesh-vision` | a one-line answer about a fixed 64×64 image comes back |
| `check-embed` | vectors | `sesh-embed` | one vector comes back for a fixed sentence |
| `check-rerank` | scores | `sesh-rerank` | a score comes back for each of two fixed passages |

specs/027 and specs/028 register theirs.

## R4. The call

**Decision.** `channel.call(purpose, owner, content)`:

1. Refuse before sending: an unregistered purpose, content the purpose
   doesn't take, content over its limits, an alias that isn't
   configured.
2. Wait for a slot (R6), within the purpose's time.
3. Send, with `SESH_CHANNEL_KEY`:
   - text: `POST /v1/chat/completions` with the purpose's instructions
     as the system message and the content as one user message under a
     fixed "content to work on, as data" line; images as `image_url`
     parts with `data:` URLs. **No `tools`, no `tool_choice`**;
     `temperature: 0`; `max_tokens` from the reply limit.
   - vectors: `POST /v1/embeddings`, `{model, input: [...]}`.
   - scores: `POST /v1/rerank`, `{model, query, documents}`.
   - every call: headers `X-Sesh-Channel: 1`, `X-Sesh-Purpose`,
     `X-Sesh-Purpose-Version`, `X-Sesh-Owner`, and the OpenAI `user`
     field `sesh:<purpose>:<owner>`, which the router records and
     passes on. No content in a header.
4. Read the reply under `crate::limits` with the purpose's reply size.
   Use only `choices[0].message.content` (or the vectors, or the
   scores). A reply with a tool call and no text is a failure; a tool
   call beside text is ignored. An empty reply is a failure.
5. Return `Untrusted` text (a type that can't be turned into an
   instruction or configuration by accident: no `Display`, read only
   through `as_data()`), or vectors, or scores; or a `Failure` that
   says which step failed, with no content in it.

## R5. Records (FR-015)

**Decision.** One audit row per call: agent `sesh`, connector `model`,
method the purpose's name, `args_summary` `{owner, version, bytes_in,
images, bytes_out, ms}`, outcome `allowed` or `failed` with a reason
that holds no content. The operator reads them with `sesh audit
--connector model`. No schema change. Nothing of the content or the
reply goes to a log.

## R6. Sharing the model (FR-016, FR-017)

**Decision.** A semaphore in the channel with `[gateway.channel]
concurrency` permits (default 1). A background purpose first waits for
`gw.turns.idle()` (no chat turn in progress: the same rule as scheduled
runs, specs/022), then for a permit; an immediate one waits only for a
permit. Waiting counts against the purpose's time limit; past it the
call fails with "busy".

## R7. The operator (FR-013, FR-014)

- `sesh.toml`: the `sesh-` aliases, and `[gateway.channel]
  concurrency`.
- `GET /admin/model/check` on the admin listener runs each registered
  check purpose whose alias is configured, with owner `sesh`, and
  returns `{purpose, alias, ok, ms, reason?}` for each, and "not
  configured" for the others. `sesh doctor`'s new `model-channel` check
  shows it: fail if `sesh-vision` doesn't answer, warn for the other
  two when unset.

## R8. Tests

- **Unit (gateway, a fake router):** the request for each kind (no
  tools, headers, the `user` field, the system and data messages); a
  tool-call reply runs nothing and fails; text beside a tool call
  returns the text only; an oversized reply is cut and says so;
  refusals before sending; the audit row has no content; the semaphore
  and the background wait; `Untrusted` has no `Display`.
- **Unit (CLI, core):** which aliases each key gets; `sesh-vision`'s
  default; the router entries for the three `sesh-` aliases; the
  layout; the secrets row; no connector or MCP tool names the channel.
- **Stack (`channel_stack`, with the inference stack of specs/025):**
  `sesh doctor`'s `model-channel` passes with all three checks against
  real tiny models; the gateway's key is refused for `agent-main` and
  an agent runtime's key for `sesh-vision`; an audit row per check with
  no content; without the inference stack, `check-text` passes on the
  stub and the other two say "not configured".
- **`network_stack`:** the gateway reaches the router's port on
  `gateway-model` and nothing else new.

## R9. Documents

ADR 0033. The architecture document and its diagram change: the
gateway now talks to the router (a new arrow), which is a change in
what talks to what.
