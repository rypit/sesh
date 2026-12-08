# Research: A person's grant, and their calendar

Google's side is from its documentation, read on 2026-12-08, and is
recorded in `contracts/google-calendar-tools.md`.

## R1. A feature's id with underscores

- **Decision**: `[a-z][a-z0-9]*(_[a-z0-9]+)*`. `agents::split_name`
  goes; `agents::resolve(registry, name)` finds the one feature and
  action whose `tool_name` equals it. `declare::check` already refuses
  two actions with one tool name, which is what makes the lookup
  unambiguous.
- **Rationale**: the name an engine accepts (`[A-Za-z0-9_-]`) is
  unchanged; only the gateway's reading of it changes.
- **Alternatives**: `feature__action` (changes every tool's name);
  longest-prefix splitting (a lookup with extra steps).
- **Also touched**: the stub's `split_once('_')` and the eval suite's;
  both get the feature and action from the tool list they are given.

## R2. Where the OAuth client comes from

- **Decision**: the person types the client id and secret into the
  connect card, as a site login is typed into the credential card
  (constitution III: "a one-time form the person fills"). The operator
  makes the Google Cloud project and hands the two values over.
- **Rationale**: no new operator command, no secret on a command line,
  and the form, its grant and its audit row already exist in shape.
- **Alternatives**: an operator command reading standard input (ADR
  0045's first draft): a new admin route and CLI path for one value;
  an install-wide client: personal mode admits one account.

## R3. The consent

- **Decision**: authorization code with PKCE (S256), `access_type=
  offline`, `prompt=consent`, a `state` of 32 random bytes kept in
  memory with the owner, feature, verifier and expiry (ten minutes,
  single use). The redirect address is `{cards_base}/grant/back`. The
  card's Connect button posts, gets a single-use address of the
  gateway's own (`/grant/go/<nonce>`), and opens it in a window; that
  route redirects to the authority.
- **Rationale**: the consent page can't be framed, so the card must
  leave its frame; it leaves only to the gateway's own address, never
  to one built from outside text.
- **Alternatives**: the device flow (Google restricts its scopes);
  a loopback redirect (the gateway is not on the person's machine).

## R4. Tokens

- **Decision**: the refresh token and the client live in the secret
  store under `store_key`'s rule (new suffix `__G<digest>` for a
  grant's parts). An access token lives in a map in memory keyed by
  owner and feature, refreshed under a per-key lock 60 seconds before
  it lapses. `invalid_grant` on refresh forgets the grant.
- **Rationale**: one refresh at a time; nothing short-lived is stored.

## R5. The MCP call

- **Decision**: one POST per call through the outside handle of the
  feature's component: headers and `_meta` as the contract says, the
  reply parsed as JSON or as the last JSON-RPC `data:` line of an
  event stream. `isError` results and JSON-RPC errors become refusals
  in fixed words, with the service's error name (`UserDeniedAction`,
  `AdminPolicyBlock`) matched, never shown.
- **Alternatives**: `rmcp`'s client (stateful sessions the servers
  don't keep; its elicitation is the 2025 shape).

## R6. Google's confirmation

- **Decision**: a handler's MCP call that comes back `input_required`
  returns `Refusal::Confirm`. The kernel rolls the handler back, and
  for an agent's call stores a confirmation (the action, the arguments
  as called, the tool, the message, the choices offered, the state),
  puts its card on the run and tells the agent the person is being
  asked. From the operator or a card's button it is refused in fixed
  words. The person's answer on the card runs the same action through
  the kernel with the answer on `cx`, which the MCP caller adds to the
  one tool call it was given for.
  - A change: allow once, or don't allow.
  - A read: always allow, or don't allow. The repeated read's result
    is not kept; the agent is told to call again. A read for which
    Google offers no tool-wide "always" is refused.
- **Rationale**: the handler is deterministic in its arguments, so the
  repeat sends what the state is bound to. Nothing is answered without
  the person.
- **Alternatives**: a second phase of the kernel's ask (reads have no
  ask; its states are the most tested path); answering with sesh's own
  yes (ADR 0045, rejected).

## R7. What is left out of this spec

- An agenda card and a `show` action: a card is drawn from the
  owner's rows, and events are not stored.
- A conflict note on the ask (`Ask::Reading`).
- A `sesh doctor` check: `sesh google_calendar status <owner>` says
  whether a client is set, a grant held and the mapped tools present.
- Revoking a removed person's grant at Google: their stored parts are
  forgotten with the rest of what `sesh user remove` forgets, if it
  forgets credentials today; otherwise a follow-up.

## R8. Tests without Google

- **Decision**: `FakeService` in feature and kernel tests; in the stub,
  `fakes/google_calendar.rs` (an MCP server with scripted events and a
  scripted confirmation) and `fakes/oauth.rs` (an authority whose
  consent page answers at once). A test stack's `[outside]` points
  `google-calendar` and `google-oauth` at them.
