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
- `Refusal::Confirm(Box<Pending>)`: `Pending { tool, message, always,
  state }` (`always`: the service offers "always allow this tool").
- `Refusal::NeedGrant` and `Effect::NeedGrant`: the call needs a grant
  its owner hasn't given.

## Stored

### The secret store

| Key | Holds |
| --- | --- |
| `FEATURE__NAME__G<digest(owner, "client")>` | the client's id and secret, as JSON |
| `FEATURE__NAME__G<digest(owner, "refresh")>` | the refresh token |

There is no table of grants: a person is connected exactly while
their refresh token is in the secret store, and the store is asked.

### `confirmations` (core, owner-scoped)

| Column | |
| --- | --- |
| `id` | 16 random bytes, hex |
| `owner`, `agent`, `run` | whose call it was |
| `feature`, `action`, `args` | the call, as made |
| `reads` | the action is a read |
| `tool` | the one tool call the state is bound to |
| `message` | the service's message, made plain, cut to 2,000 characters |
| `always` | the service offered "always allow this tool" |
| `state` | the opaque state; erased once answered |
| `created_at`, `expires_at`, `answered_at` | seven days at most |
| `status` | `pending` → `allowed` \| `denied` \| `expired` |
| `outcome` | `done`, `refused` or `failed`, once the repeat ran |

`pending → allowed` and `pending → denied` are a compare-and-set; one
answer wins. The agent is told once, by a notice (`core/effects.rs`).

### `asks.outcome`

Gains `waiting`: the person said yes to the action's own ask, and the
call then needs them to connect, or the service's own confirmation.
The ask's card gives way to that card (`Answered::Waits`).

## In memory

- **Consent**: `state → { owner, feature, verifier, expires }`, and
  `nonce → state` for the window's first address. Lost on restart.
- **Access tokens**: `(owner, feature) → { token, until }`.

## What `google_calendar` returns

- **Event**: `id`, `calendar`, `title`, `start`, `end`, `zone`,
  `all_day`, `place`, `notes`, `people[] { name, address, answer }`,
  `repeats`. Never stored.
- **Calendar**: `id`, `name`.
- **Free time**: `free[] { start, end }`, and `unchecked[]`: the
  addresses of this call's that the service left out.

An event's id is at most 200 characters; a time is 1 to 40 characters
in the schema and checked by the handler (`YYYY-MM-DDTHH:MM[:SS]`, no
offset).
