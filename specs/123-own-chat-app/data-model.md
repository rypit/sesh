# Data Model: sesh's own chat app

## Gateway tables (new)

Every table is the core's (`core/signin/`), created in the gateway's
schema with the others (`core/tables.rs`). Rows that belong to a person
carry `owner` under forced row-level security; a lookup by token hash
runs as the core before the owner is known, then the transaction is
bound to the owner it found.

### `signin_methods`

| Field | Type | Rule |
| --- | --- | --- |
| id | uuid | |
| owner | text | a user in the users file |
| kind | `password` or `passkey` | at most one `password` per owner |
| hash | text | Argon2id PHC string (password only) |
| credential | jsonb | webauthn-rs's stored credential (passkey only), no private key exists server-side |
| device | text | ≤ 60 characters, the person's or the browser's name (passkey) |
| added_at | timestamptz | |
| used_at | timestamptz | null until first use |

Rules: an owner past first sign-in has at least one row; removing the
last is refused (FR-014).

### `signins`

| Field | Type | Rule |
| --- | --- | --- |
| token_hash | bytea | SHA-256 of the 256-bit token; primary key |
| owner | text | |
| device | text | ≤ 60 characters, from the browser |
| began_at, used_at | timestamptz | `used_at` updated at most once a minute |
| ended_at | timestamptz | null while live |

State: live → ended (sign-out, sign-out elsewhere, password change for
the others, user removed, or `used_at` + 30 days passed). An ended row
is deleted after 30 days.

### `first_links`

| Field | Type | Rule |
| --- | --- | --- |
| token_hash | bytea | primary key |
| owner | text | |
| made_at, ends_at | timestamptz | `ends_at` = `made_at` + 24 h |
| spent_at | timestamptz | null until used |

State: open → spent | expired | replaced (a newer link for the owner
deletes every open one).

## The person's folder (spec 122 layout, now written by the core)

The layout, headers and message form stay exactly as spec 122's
data model gives them (`specs/122-past-chats/data-model.md`): parts
`001.md`, `002.md`, … of twenty messages each, under
`chats/<yyyy>/<mm>/<yyyy-mm-dd>-<chat id>/`. Two keys are added to
`001.md`'s header:

| Key | Value |
|-----|-------|
| `name` | the chat's name: the first message's first words (≤ 60 characters), or the person's rename |
| `main` | `true` for the agent's main chat, absent otherwise |

A chat id is now sesh's own: 12 lowercase base32 characters, random
(in place of Open WebUI's). A person has at most one chat per agent
with `main: true`. What a message holds is unchanged: no thinking, no
tool call or result, no answer to an ask; a mark where a card was shown
or a file attached.

## Not kept

- The page keeps nothing but the theme choice (`localStorage`) and what
  it shows.
- The chat app's container keeps nothing.
- The last browser zone is spec 124's.

## Users file (`sesh-core`)

`users[].email` and `users[].webui_id` go. `[gateway] webui_origins`
becomes `app_origins` (origins people open the chat app at; the first
https one is the passkeys' relying party). `schedules.webui_url` and
`schedules.webui_public_url` go; a notification's link is built from
the first of `app_origins`.
