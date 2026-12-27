# Contract: the chat app's API (`/api`)

The page calls these on its own origin; the chat app's server forwards
`/api/` to the gateway's chat listener unchanged but for the client's
address (research R1, R9). Bodies are JSON unless said; times are RFC
3339 in UTC.

## 1. Every request

- Refused **403** before anything else unless: the `__Host-sesh` cookie
  names a live sign-in; `Origin` is one of `[gateway] app_origins` (or
  the loopback origin of the chat app's port); and `X-Sesh-Page: 1` is
  present. §2's sign-in routes need the last two only.
- The owner is the sign-in's. No route takes an owner, user or scope;
  an agent id, chat id, file id or answer code in a request names a
  thing that must be the owner's, or the answer is **404**, the same as
  for a thing that doesn't exist.
- A refusal is audited once with no content; no route's answer names
  another person's anything.
- Plain http off the loopback address: **403** with
  `{"error": "https"}`; the page says to use the https address.

## 2. Signing in

| Route | Body | Answer |
|---|---|---|
| `POST /api/signin/password` | `{user, password, device}` | 204 + cookie; 401 `{"error":"signin"}` for any wrong part; 429 with `retry_after` while slowed |
| `POST /api/signin/passkey/begin` | — | WebAuthn request options (discoverable) |
| `POST /api/signin/passkey/finish` | the browser's assertion, `device` | 204 + cookie; 401 |
| `POST /api/first/check` | `{token}` | `{user}` if open; 410 `{"error":"link"}` if spent, expired, replaced or unknown |
| `POST /api/first/password` | `{token, password, device}` | 204 + cookie; spends the link |
| `POST /api/first/passkey/begin` | `{token}` | WebAuthn creation options for that user |
| `POST /api/first/passkey/finish` | `{token, attestation, device}` | 204 + cookie; spends the link |
| `POST /api/signout` | — | 204; ends this sign-in, clears the cookie |
| `POST /api/signout/others` | — | 204; ends every other sign-in of the owner |

## 3. Account

| Route | Answer |
|---|---|
| `GET /api/me` | `{user, agents: [{id, name}], methods: [{id, kind, device, added_at, used_at}], signins: [{current, device, used_at}], https_origin}` |
| `POST /api/methods/password` | `{current?, password}`: sets or changes; asks `current` when one exists; ends other sign-ins |
| `POST /api/methods/passkey/begin`, `/finish` | adds a passkey; 401 `{"error":"fresh"}` when the sign-in is older than 10 minutes and no fresh check was made |
| `DELETE /api/methods/{id}` | 409 `{"error":"last"}` for the last method |

## 4. Chats

| Route | Answer |
|---|---|
| `GET /api/chats?agent=&q=` | `[{id, agent, name, main, began, last}]`, main chats first, then newest; `q` matches names and words (the library, chat kinds) |
| `POST /api/chats` | `{agent}` → a new chat `{id}` |
| `GET /api/chats/{id}` | `{id, agent, name, main, messages: [{n, who, at, text, cards: [{id, address}], files: [{id, name, type, size}]}]}` |
| `PATCH /api/chats/{id}` | `{name}` (≤ 60 characters) |
| `DELETE /api/chats/{id}` | 204; the folder change is the person's; 409 for a main chat |
| `POST /api/chats/{id}/messages` | `{text, files: [ids]}` → `text/event-stream` (§5); 409 `{"error":"busy"}` while a turn of this agent runs |
| `POST /api/chats/{id}/stop` | 204; the turn ends, what was written stays |

## 5. A reply's events

`event: started` `{}` · `event: thinking` `{text}` (pieces; only when the
model sends them) · `event: text` `{text}` (pieces, after core/links) ·
`event: card` `{id, address}` · `event: file` `{id, name, type, size}` ·
`event: ended` `{how: "done"|"stopped"|"failed", n}`.

Thinking and text pass the same link check (ADR 0086). Nothing else is
sent: no tool call, no tool result, no other chat's content.

## 6. The person's events: `GET /api/events`

`text/event-stream` for the owner only: `message` `{chat, n}`,
`chat` `{id, change: "made"|"renamed"|"deleted"}`, `card` `{id}` (its
state changed; the frame reloads). The page fetches what it needs after
each.

## 7. Files and answers

| Route | Answer |
|---|---|
| `POST /api/files` | `multipart/form-data`, one file → `{id, name, type, size}`; 413 over the limit; 415 for a refused kind |
| `GET /api/files/{id}` | the file, `Content-Disposition: attachment` unless an image or a PDF, owner only |
| `POST /api/answers` | `{code}` from a card's `sesh:answer` → 204; the ask's or confirmation's state changes; 410 for a spent or expired code |
