# Data model

## A feature's id

`[a-z][a-z0-9]*(_[a-z0-9]+)*`, not `core`, not `execute`. A tool's
name is `<id>_<action>`, unique over the registry.

## Declared (code)

- `CredentialKind::Grant`, on a `Credential { whose: Person }`, with
  `Grant { authority: &Authority, scopes: &[&str], service: Words }`.
- `Authority { component, authorize, token, revoke }`: fixed
  addresses; the operator's `[outside] <component>` moves all three to
  one base (a test stack).
- `Refusal::Confirm(Box<Pending>)`: `Pending { component, tool,
  message, offered, state }`.

## Stored

### The secret store

| Key | Holds |
| --- | --- |
| `FEATURE__NAME__G<digest(owner, "client")>` | the client's id and secret, as JSON |
| `FEATURE__NAME__G<digest(owner, "refresh")>` | the refresh token |

### `grants` (core, owner-scoped)

`owner`, `feature`, `connected_at`. A row exactly while a refresh
token is stored. Never a token, a scope list from outside, or an
account's address.

### `confirmations` (core, owner-scoped)

| Column | |
| --- | --- |
| `id` | 16 random bytes, hex |
| `owner`, `agent`, `run` | whose call it was |
| `feature`, `action`, `args` | the call, as made |
| `reads` | the action is a read |
| `tool` | the one tool call the state is bound to |
| `message` | the service's message, made plain, cut to 2,000 characters |
| `offered` | which of the choices sesh knows the service offered |
| `state` | the opaque state; erased once answered |
| `created_at`, `expires_at` | seven days at most |
| `status` | `pending` → `allowed` \| `denied` \| `expired` |
| `outcome` | `done`, `refused` or `failed`, once the repeat ran |
| `told_at` | when the agent was told, once |

`pending → allowed` and `pending → denied` are a compare-and-set; one
answer wins.

## In memory

- **Consent**: `state → { owner, feature, verifier, expires }`, and
  `nonce → state` for the window's first address. Lost on restart.
- **Access tokens**: `(owner, feature) → { token, until }`.

## What `google_calendar` returns

- **Event**: `id`, `calendar`, `title`, `start`, `end`, `zone`,
  `all_day`, `place`, `notes`, `people[] { name, address, answer }`,
  `repeats`. Never stored.
- **Calendar**: `id`, `name`.
- **Free time**: `start`, `end`.
