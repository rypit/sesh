# 0117. sesh has its own chat app, and Open WebUI goes

- **Status**: Proposed; amended by 0118
- **Date**: 2026-12-27
- **Feature**: specs/123-own-chat-app
- **Supersedes / Amends**: supersedes ADR 0025 (Open WebUI's hardening),
  0062 (Open WebUI's styles), 0064 (Open WebUI's admin can't export),
  0067 (the chat's admin account) and the Open WebUI part of 0052;
  amends 0014 (the chat relay), 0029 (the gateway's key for a person's
  chats), 0036 (files), 0037 (frames in the chat), 0040 (cards in place
  of links), 0068 and 0077 (only the signed-in chat decides; a press is
  the answer, with no confirm window), 0102 (files go straight to sesh)
  and 0114 (the core keeps the chat files; no "is it still there" check)

## Context

Open WebUI has been sesh's chat since ADR 0012. Over a year sesh pinned
off most of it (`webui::PINS`, some thirty switches checked on every
upgrade), relayed its chats through the gateway, kept its own copy of
each chat (ADR 0114), and asked Open WebUI with a key per person whether
a chat still existed. Setting up on the reference Mac, the owner met a
ten-minute wait for a sign-in link and Open WebUI's own confirm window
on every press of a card, both there because Open WebUI, not sesh, owns
accounts and the chat. On 2026-12-26 he decided: "We're going to scrap
open webui", replaced by "Our own frontend", and chose a plain page in a
container of its own, passwords and passkeys with a one-time first
link, cards in frames, the gateway reading chats from the folder, an
installable web app, and voice later.

## Decision

1. **The chat app is sesh's.** A container, `chat-app`, runs
   `sesh-gateway app`: it serves the page (`app/`: HTML, CSS and ES
   modules, no build step, no package) from files embedded at build
   time, and forwards `/api/` to the gateway's chat listener, so page,
   sign-in and API share one origin (R1, R9). It holds no secret and no
   data, on network `app` (to the gateway) and `app-edge` (its port,
   `127.0.0.1:31337`).
2. **The gateway keeps who is signed in.** Passwords as Argon2id
   hashes (12 characters at least), passkeys through WebAuthn with user
   verification, a first link of 24 hours from `sesh user add` or `sesh
   user link` through the admin port, its token in the address's
   fragment. A sign-in is a 256-bit token in a `__Host-sesh` cookie
   (`HttpOnly`, `Secure`, `SameSite=Strict`), kept as its SHA-256, ended
   30 days after its last use, on sign-out, on a password change for the
   others, and when the user is removed. Every `/api` request but
   sign-in carries the cookie, an `Origin` in `[gateway] app_origins`
   and `X-Sesh-Page: 1`, or is refused before anything else (R2, R3,
   R4). Failed sign-ins are slowed per user name, never by network
   address: behind `tailscale serve` everyone shares one, so one
   person's mistakes would slow every other (the owner, 2026-12-27).
3. **The core keeps the chats.** `core/chats/` is the only writer and
   reader of `chats/` in the person's folder, in spec 122's layout, with
   a chat's name and whether it is the agent's main chat in its header.
   It writes the person's message before the turn and the reply after
   it, a background result into the main chat, and a delete in one
   commit as the person's. The turn is built from these files and the
   new message, never from a history the page sends (R5). `past_chats`
   keeps the library's index and `read`; its hourly check and the
   core's question to Open WebUI go.
4. **A reply streams as events.** Started, thinking, text, card, file,
   ended, over server-sent events; the model's thinking passes the same
   link check as the text (ADR 0086) and is not kept. A per-person
   event stream carries results and changes from another device
   (R6, R7).
5. **A press is the answer.** Cards stay the gateway's pages on the
   approvals port, framed only by `app_origins`; `card.js` posts
   `sesh:height` and `sesh:answer` with the one-use code, and the page
   posts the code with the sign-in to `/api/answers`. Every check of
   `Kernel::answer_in_chat` stays; the owner comes from the sign-in.
   The confirm window goes: the page that presses is the owner's own
   signed-in page (R8; amends 0068 and 0077).
6. **Files go straight to sesh** (`/api/files` into `core/blobs.rs`);
   `refs::Shelf` goes (amends 0102).
7. **Times reach the page as moments** in UTC and are written in the
   browser's zone; storing a zone with each time is spec 124 (R12).
8. **Everything of Open WebUI's goes**, built fresh with no alias: its
   services, database, cache, networks, secrets, admin account, pins,
   the CLI's and the gateway's seams, the stub's fake, `webui_origins`,
   `users[].webui_id` and the email link (R14). The constitution's
   principle IV and its Languages constraint are amended (4.2.0): the
   chat's user comes from the person's sign-in, and the page's scripts
   run in the browser with no authority.

## Consequences

- An operator upgrading has nothing to carry over: sesh has no users
  yet. `sesh user add` prints a first link; `sesh user link` a new one.
- A phone reaches the chat app and the cards through `tailscale serve`
  on 31337 and 7002, both listed as https origins in `sesh.toml`.
- sesh now writes and maintains a web page and a sign-in system, which
  Open WebUI did for it; the page is small (about ten modules) and
  tested with `node --test` for its pure parts and the stack groups
  for the rest.
- The principles test's component map loses Open WebUI and gains the
  chat app's server.
- Editing a sent message and asking for another reply are left out
  for now.

## Alternatives considered

- **Keeping Open WebUI** and patching around it: its accounts, chat
  store, confirm window and ways out stay, and every upgrade adds
  switches to check.
- **The gateway serving the page itself**: one container fewer, but
  the owner chose a container of its own, and the gateway would mix a
  static site with the trusted plane.
- **A framework with a build step** (React, Svelte): a toolchain and
  packages for a page of a few screens; the owner chose plain files.
- **Sending the history from the page**: lets a page rewrite what was
  said; the owner chose the gateway reading the folder.
