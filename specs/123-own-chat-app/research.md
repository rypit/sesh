# Research: sesh's own chat app in place of Open WebUI

Each entry: Decision, Rationale, Alternatives considered. Facts about
today's code were read on main at 3295bd6 (2026-12-27).

## R1. One origin for the page, its sign-in and its API

**Decision**: the chat app's server (`sesh-gateway app`, in a container
named `chat-app`) serves the page's files and forwards every request
under `/api/` to the gateway's chat listener (`CHAT_PORT`, 7003), on
network `app`. The browser sees one origin, so the sign-in cookie is
first-party and `SameSite=Strict`. Cards stay on the approvals port
(7002), a second origin, framed under `frame-ancestors` of the chat
app's origins only.

**Rationale**: a cookie across two origins needs `SameSite=None` and
CORS with credentials, both weaker and both easy to get wrong. The
forwarder pattern already exists (`crates/sesh-gateway/src/forward.rs`,
ADR 0052): a Rust process with no secret, on an internal network and an
edge network for its published port.

**Alternatives considered**: the page calling the gateway's port
directly (cross-origin credentials, CORS); the gateway serving the page
itself (the owner chose a container of its own, choice 2); an adopted
web server such as Caddy (a new component and image for what forward.rs
nearly does).

## R2. Sign-in tokens and request checks

**Decision**: a sign-in is a 256-bit random token in a cookie named
`__Host-sesh`, `HttpOnly`, `Secure`, `SameSite=Strict`, `Path=/`; the
gateway keeps only its SHA-256, the owner, when it began, when it was
last used and the device's name the page reports. It ends 30 days after
its last use (clarification Q4), on sign-out, on "sign out everywhere
else", on a password change (for the others), and when the operator
removes the user. Every `/api` request but sign-in itself must carry
the cookie, an `Origin` equal to one of `[gateway] app_origins`, and
the header `X-Sesh-Page: 1` (a header a cross-site form can't send),
or it is refused 403 before anything else, audited once with no
content.

**Rationale**: `__Host-` binds the cookie to the exact origin with no
domain; `HttpOnly` keeps it from the page's scripts (FR-007); the
custom header and `Origin` check close cross-site requests even if a
browser mishandles `SameSite`. Browsers treat `http://127.0.0.1` and
`http://localhost` as secure contexts, so the same cookie works on the
host itself over plain http (FR-016).

**Alternatives considered**: JWTs (no revocation without a list
anyway); a CSRF token in the page (equivalent with more state).

## R3. Passwords and passkeys

**Decision**: passwords hashed with Argon2id (`argon2` crate, RustCrypto,
pure Rust; m=19 MiB, t=2, p=1, OWASP's minimum), at least 12 characters,
compared in constant time. Failed sign-ins are slowed per user name (a
delay doubling from 1 s to 60 s after five failures, reset on success),
a passkey's once its credential names its owner, counted in the audit as
`signin-failed` with no password. Nothing is slowed by network address
(the owner's answer, 2026-12-27): behind `tailscale serve` everyone
reaches the chat app from one address, so one person's wrong tries would
slow every other person, and a name known to someone would let them slow
that person's passkey too. At most four Argon2 checks run at once, so
tries on many names can't exhaust the host's memory. Passkeys through `webauthn-rs` (the Kanidm project's,
the most used Rust WebAuthn library): registration and authentication
ceremonies with the relying party id set to the host of the first https
origin in `[gateway] app_origins` (or `localhost` on the host), user
verification required, discoverable credentials so "Sign in with a
passkey" needs no user name.

**Rationale**: both are the standard choices; Argon2id is OWASP's first
pick. `webauthn-rs` links OpenSSL through `openssl-sys`: the task that
adds it (T020) checks `cargo deny` and the image build first, and if
either refuses it, takes `webauthn-rp` (pure Rust, smaller) instead;
the contract (contracts/app-api.md §2) is the same either way.

**Alternatives considered**: bcrypt (weaker against GPUs); building
WebAuthn by hand (CBOR and attestation parsing: not to be written
ourselves); slowing by address as well (one
person's mistakes slow everyone behind the same proxy); taking each
person's address from Tailscale's forwarded header (a header sesh would
have to trust, and keep anyone else from setting).

## R4. First sign-in links

**Decision**: `sesh user add <name>` and `sesh user link <name>` ask the
gateway, through the operator's admin port (`core/commands.rs`), for a
link for that user. The gateway makes a 256-bit token, keeps its hash,
the owner and an expiry of 24 hours, ends every older link of that
user, and returns `https://<app origin>/first#<token>` (the token in the
fragment, so no server log or proxy sees it). The page posts the token
to `/api/first` with the new password or passkey; the gateway spends it
in the same transaction. `sesh user unlink` goes.

**Rationale**: the operator already runs these commands; a link through
the admin port keeps the CLI off the database. The fragment keeps the
token out of every access log.

**Alternatives considered**: the CLI writing the row itself (a second
writer of the gateway's tables); a code typed by hand (longer to send).

## R5. The core keeps the chats

**Decision**: the core takes over the chat files spec 122 lays out in
the person's folder (`chats/<year>/<month>/<date>-<chat id>/NNN.md`,
parts of twenty messages, a header naming the agent, the chat's name,
whether it is the agent's main chat and when it began). A new core
module, `core/chats/`, is their only writer, through `core/folders`,
one commit per change; it writes the person's message before the turn
and the reply after it, and a background result into the main chat.
The turn (`core/runs/turn/`, ADR 0109) is handed the chat's messages
read from these files, in place of the history Open WebUI sent. The
`past_chats` feature keeps the library's index of these files and its
`read` tool (it is still told what was said after a turn, through
`Keeps::chats`); its hourly check and the core's `chats.rs` (which
asked Open WebUI whether a chat was still held) go. Deleting a chat
removes its directory in one commit recorded as the person's (origin
`person`), and the index drops its items.

**Rationale**: the owner chose "gateway reading folder" (choice 5). The
core can't ask a feature for a turn's history (a feature is never named
by the core, and the owner called the one such question that exists,
`cx.known`, "a code smell"); the chat is the core's own business, as
the turn is.

**Alternatives considered**: keeping chats in a gateway table (the
owner wants the folder to be the primary store); the page sending
history (choice 5 said no; it also lets a page rewrite what was said).

Spec 121 (on its branch, unmerged) changes how a long chat's history is
cut; whichever lands second takes the other's rule into the turn's
input.

## R6. A reply as server-sent events

**Decision**: `POST /api/chats/{id}/messages` answers
`text/event-stream`; events, in order: `started` (the turn began),
`thinking` (text pieces, only if the model sends them), `text` (pieces),
`card` (a card's frame address), `file` (a handed-over file), `ended`
(how: `done`, `stopped`, `failed`). The page reads it with `fetch` and
a stream reader (no `EventSource`, which can't POST). The turn runs on
in the gateway if the page goes away; what it wrote is in the chat's
files, and the page reloads the chat on reconnect. `POST
/api/chats/{id}/stop` ends the turn at the runtime (the relay already
cancels a turn when its caller goes; stop makes that explicit).

The model's thinking is already streamed by the runtime
(`runtime/src/agent.js`, `reasoning-delta`) and passed through by the
seam (`seams/runtime/reply.rs`), but `runs/turn` drops it before the
link check (`runs/turn/mod.rs`); now it passes the same check as the
reply's text (ADR 0086) and is sent as `thinking`, and is not written
to the chat's files (FR-022).

**Rationale**: SSE over fetch is plain HTTP, needs no library and
survives proxies such as `tailscale serve`.

**Alternatives considered**: WebSockets (a second protocol to secure for
no gain); polling (latency).

## R7. A per-person event stream

**Decision**: `GET /api/events` (SSE) carries, for the signed-in person
only: a message added to one of their chats (from another device or a
background run), a chat renamed, deleted or made, a card's state
changed. It is fed by an in-memory hub per owner in the gateway; a
reconnecting page reloads what it shows. Notifications (ntfy) are
unchanged in what rings; their link opens
`https://<app origin>/#chat=<id>`.

**Rationale**: FR-025 and User Story 5; the hub is the same shape as
the wake the runs already use (`Rows::wake`).

**Alternatives considered**: the page polling each chat.

## R8. Cards and answers

**Decision**: cards stay the gateway's pages on 7002; `who_may_frame`
names `[gateway] app_origins` in place of `webui_origins`. `card.js`
posts `{type: "sesh:height", height}` to its parent in place of
Open WebUI's `iframe:height`, and for a press on an ask or a
confirmation, `{type: "sesh:answer", code}` in place of
`input:prompt:submit`. The page accepts a message only from a frame it
made (`event.source`), and posts the code to `/api/answers` with the
sign-in; `Kernel::answer_in_chat` keeps every check it has (the code is
one-use, for its ask only, ten minutes, the owner's) and takes the owner
from the sign-in in place of Open WebUI's header. Frames are
`sandbox="allow-scripts allow-forms allow-popups"`, never
`allow-same-origin`, as Open WebUI framed them.

**Rationale**: threat model F6 still holds: the card's address and the
code decide nothing without the owner's sign-in. The confirm window was
Open WebUI's, because Open WebUI could not know the press came from
the signed-in person; the chat app's own page can.

**Alternatives considered**: the card posting to the gateway itself
(the frame has no cookie, by design); drawing cards natively in the page
(the owner chose frames, choice 4).

## R9. Serving the page

**Decision**: `sesh-gateway app` embeds the files of `app/` with
`include_bytes!`, from a fixed table in `crates/sesh-gateway/src/app.rs`
that a test checks against the folder (a file added to `app/` and not
the table, or the other way, fails). It serves them with `Cache-Control:
no-cache` and an `ETag`, and these headers on every response:
`Content-Security-Policy: default-src 'self'; script-src 'self';
style-src 'self'; img-src 'self' data: blob:; connect-src 'self';
frame-src <approvals origin>; frame-ancestors 'none'; base-uri 'none';
form-action 'self'`, `X-Content-Type-Options: nosniff`,
`Referrer-Policy: no-referrer`. It forwards `/api/` to the gateway as
it came: nothing is slowed by address (R3), so no client address goes
on.

**Rationale**: no build step (choice 1) and one binary; the CSP is what
keeps a reply from loading anything (FR-006).

**Alternatives considered**: serving `app/` from a mounted folder (the
image would depend on the host's checkout).

## R10. The page: plain modules, a safe markdown, no package

**Decision**: ES modules loaded by `<script type="module">`, no
framework. A reply's markdown is drawn by `markdown.js`, a small subset
(paragraphs, line breaks, emphasis, inline and fenced code, lists,
headings drawn as bold lines, links) that builds DOM nodes with
`textContent` only; a link's address is the one the gateway already
rewrote (core/links), opened with `rel="noopener noreferrer"
target="_blank"`. No image in a reply is drawn (an image's address
becomes a link). Tested with `node --test` against cases including
hostile input (`<script>`, `javascript:` addresses, unclosed marks).

**Rationale**: VI and FR-006; Open WebUI drew markdown as HTML behind a
CSP, which this avoids altogether.

## R11. Layout, theme and install

**Decision**: one breakpoint at 768 px (chat list beside the chat at or
above it, a drawer below), a second at 900 px where card frames take
their computer size, as in the mockups; `prefers-color-scheme` with an
override the person sets in Account, kept in `localStorage`; the cards
follow the same choice through their frame's `color-scheme`. The
cards' stylesheet tokens (`cards/model/style.css`) and the page share
one theme file, `deploy/app/theme.css` (the operator's copy in the data
directory, as `custom.css` is today), served by the gateway at
`/theme.css` to cards and by the chat app to the page. A web app
manifest and `apple-mobile-web-app-*` tags make it installable; no
service worker (nothing offline, nothing cached that a sign-out must
clear).

## R12. Times on the page

**Decision**: the gateway sends every time as an RFC 3339 moment in
UTC; the page writes it with `Intl.DateTimeFormat` in the browser's
zone and clock style. Cards: `card.js` already writes `<time>` slots in
the browser's zone; the words the gateway writes today with `Clock`
(`cards/model/words.rs`, in `[gateway] time_zone`) become `<time>`
slots too (T050). Swipe: pointer events on touch and pen (drag left
up to 64 px, spring back on release) and a trackpad's `wheel` with
`deltaX`; `touch-action: pan-y` keeps vertical scrolling native.
Storing a zone with each time is spec 124 (clarification Q3).

## R13. Https for phones

**Decision**: every port stays on the host's loopback (constitution,
Network). A phone reaches the chat app through `tailscale serve` on
31337 and the cards through `tailscale serve` on 7002, as the README
already does for 7002 and ntfy's 8090; the operator lists both https
origins in `sesh.toml` (`[gateway] app_origins`,
`approvals_base_url`). A sign-in request whose `Origin` is plain http
off the loopback address is refused, and the page says to use the https
address (FR-016, clarification Q2). `sesh doctor` warns when
`app_origins` holds no https origin (passkeys and phones can't work).

## R14. What goes with Open WebUI

**Decision**: removed in one change, as built fresh (ADR 0043 d30), no
alias: the `open-webui`, `webui-port` and `redis-openwebui` services;
the `openwebui` role and database; networks `openwebui-db`,
`openwebui-redis`, `models`, `webui-front`, `webui-edge`, `chat` (the
last replaced by `app`); secrets `WEBUI_SECRET_KEY`,
`WEBUI_ADMIN_EMAIL`, `WEBUI_ADMIN_NAME`, `WEBUI_ADMIN_PASSWORD`,
`WEBUI_JWT_SECRET`, `OPENWEBUI_DB_PASSWORD`, `REDIS_OPENWEBUI_PASSWORD`,
`WEBUI_ROUTER_KEY` and every `WEBUI_CHAT_KEY_<USER>`; the router's
`models` key; `SESH_WEBUI_CSP`, `SESH_WEBUI_PORT`; `webui::PINS` and
`switches.txt`; `crates/sesh-cli/src/webui.rs`, `doctor/webui.rs`, the
sync stamp; `core/seams/webui.rs` and its fake, `core/chats.rs`, the
relay's `USER_HEADER`/`CHAT_HEADER`, `refs::Shelf`; the stub's
`fakes/webui.rs`; `MINIMUM_VERSIONS`' Open WebUI row; Dependabot's
Open WebUI rule; `users[].webui_id` and the email link; `[gateway]
webui_origins`, `schedules.webui_url`, `schedules.webui_public_url`.
ADRs 0025, 0052 (Open WebUI part), 0062, 0064 and 0067 are marked
superseded by 0117; 0014, 0029, 0036, 0037, 0040, 0068, 0077, 0102 and
0114 amended by it.
