# Implementation Plan: sesh's own chat app in place of Open WebUI

**Branch**: `claude/project-thread-akfq22` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/123-own-chat-app/spec.md`

## Summary

Open WebUI leaves the stack. In its place a container of sesh's own,
`chat-app`, serves a set of plain pages (HTML, CSS and ES modules, no
build step, no npm package) on the host's loopback port 31337 and
forwards its `/api/` paths to the gateway's chat listener, so the page,
its sign-in and its API share one origin. The gateway becomes the only
keeper of who is signed in (passwords and passkeys, a first sign-in
link from `sesh user add`, sign-ins that last 30 days since last use),
of every chat (the core takes over writing and reading the files spec
122 keeps in the person's folder, and puts each turn together from
them), and of every answer to a card (a press counts when the owner's
own signed-in page sends it, with no confirm window). Cards stay the
gateway's pages on the approvals port, framed only by the chat app's
origins. Replies stream to the page as server-sent events carrying
text, the model's thinking, cards and files; a per-person event stream
carries background results and changes made on another device.
Everything Open WebUI needed (its service, database, cache, networks,
secrets, admin account, pins, the CLI's seam, the gateway's seam, the
doctor's checks, the hourly "is the chat still there" check) is
removed. Times reach the page as moments and are written in the
browser's zone; storing a zone with every time is spec 124.

ADR 0117 records the decision; the constitution's principle IV and its
Languages constraint are amended (4.1.0 → 4.2.0).

## Technical Context

**Language/Version**: Rust (workspace toolchain, `rust-toolchain.toml`)
for the gateway, the CLI and the chat app's server; plain JavaScript
(ES modules, as browsers run them) for the page; no TypeScript, no
bundler.

**Primary Dependencies**: existing workspace crates (axum, tokio, sqlx,
serde, jiff, gix through `core/folders`). New: `argon2` (RustCrypto,
password hashes), `webauthn-rs` (passkeys; research R3). No JavaScript
package at all.

**Storage**: the gateway's Postgres for sign-in methods, sign-ins and
first sign-in links (new tables, owner column, forced row-level
security where an owner is known); the person's folder (spec 119) for
chats, as spec 122 lays them out; sesh's blob store (`core/blobs.rs`)
for files.

**Testing**: `cargo test` (kernel, core, conformance, feature and CLI
tests), the stack groups (`make stack-test`), and `node --test` for the
page's pure modules (markdown, times, stream reading), with no
dependency.

**Target Platform**: the reference Mac's Docker; the page in current
Safari (iOS and macOS), Chrome and Firefox.

**Project Type**: web service (the gateway) plus a static web app.

**Performance Goals**: the typing bubble or first words within 1 second
of sending on the household's network (SC-003); a chat of 500 messages
opens in under 1 second.

**Constraints**: every port on the host's loopback only; https for
anything off the host (Tailscale `serve`, as for cards today); the page
loads nothing from outside its own origin; no secret in the chat app's
container.

**Scale/Scope**: a household (a handful of people, a few devices each,
a few agents each). About 11 screens' worth of page code; one new core
area (sign-in), one moved (chats), one route set (`/api`), and the
removal of Open WebUI across about 90 files.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Complies? | How |
| --- | --- | --- |
| I. The control plane is the only trusted zone | Yes | Who is signed in, every scope, every answer and every chat are decided by the gateway. The chat app's server is a forwarder of sesh's own (Rust, no secret, no data); the page holds no authority, and the gateway refuses any request without a current sign-in. |
| II. One way out | Yes | Agents are untouched. The chat app's container reaches only the gateway's chat listener (network `app`) and its own published port (`app-edge`), the shape of the forwarders ADR 0052 already accepts. |
| III. Agents never see secrets | Yes | Passwords are kept only as Argon2id hashes, sign-in tokens only as hashes; none reaches an agent, a log or the audit. |
| IV. Per-user isolation | Yes, amended | The chat's user comes from the person's sign-in kept by the gateway, in place of Open WebUI's signed header; the wording of IV changes (task T004), its rule does not. Negative tests: every `/api` route refuses another owner's chat, card, file and agent (SC-006). |
| V. Side effects need approval | Yes, strengthened | An ask is still answered only by its owner in their signed-in page; the gateway still writes every word; the confirm window goes because the page that presses is now itself the signed-in owner's (ADR 0117, amends 0068 and 0077). |
| VI. Agent-authored content never becomes trusted implicitly | Yes | The page draws an agent's words only as text (no HTML from a reply), links pass `core/links` (thinking too), cards keep their one escape. |
| VII. Local-first | Yes | The page loads nothing from outside; no font or script from a CDN; no telemetry. |
| VIII. Adopt before build | Yes, justified | Open WebUI, an adopted component, is replaced by code sesh writes. Justified in Complexity Tracking: the owner's decision, and what sesh needs of a chat app is now narrower than what Open WebUI pins off. `webui::PINS`, its switches and its seams go; the component map loses Open WebUI and gains the chat app (`chat_app` module of the program). |
| IX. Swappable inference | Yes | Unchanged; the router loses its chat-app key and network. |
| X. Every guarantee is executable | Yes | New negative tests for sign-in, sessions, CSRF, origins, owner scope of every route, card answers; the principles test's map updated; stack groups rewritten to drive `/api`. |
| XI. sesh knows what it did | Yes | Unchanged; a press that runs a stored call still runs through `Kernel::stored`. |
| Languages constraint | Amended | The page's scripts run in the person's browser and hold no authority; the constraint names them beside the other untrusted-runtime code (T004, ADR 0117). |
| Network constraint ("over Tailscale only") | Yes | The README's phone steps add port 31337 to `tailscale serve`. |

Post-design re-check (after Phase 1): unchanged. The `/api` contract
takes no owner, user or agent scope from a request body or path that
the gateway does not check against the sign-in (contracts/app-api.md
§1); the card message protocol carries only a one-use code
(contracts/card-messages.md).

## Project Structure

### Documentation (this feature)

```text
specs/123-own-chat-app/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── app-api.md         # the /api routes the page calls
│   ├── card-messages.md   # what a card frame and the page say to each other
│   └── cli.md             # sesh user add/link, doctor, up
├── checklists/
│   └── requirements.md
└── tasks.md
```

### Source Code (repository root)

```text
app/                                  # the page: no build step
├── index.html                        # the one page; screens by state
├── manifest.webmanifest              # install to Home Screen
├── icons/                            # sesh's mark, PNG sizes for iOS and Android
├── style.css                         # the page's styles (shares tokens with cards)
├── js/
│   ├── main.js                       # boots, routes between screens
│   ├── api.js                        # fetch with the page's header; SSE reading
│   ├── signin.js                     # password, passkey, first sign-in
│   ├── chat.js                       # messages, composer, stop, upload
│   ├── list.js                       # chat list, search, rename, delete
│   ├── stream.js                     # reply events → typing, thinking, text, cards
│   ├── markdown.js                   # a safe subset, DOM nodes only, no innerHTML
│   ├── times.js                      # moments → browser zone; swipe for times
│   ├── frames.js                     # card frames, heights, answers
│   └── account.js                    # passkeys, password, sign-outs, theme
└── test/                             # node --test, no dependency

crates/sesh-gateway/src/
├── main.rs                           # adds the `app` command
└── app.rs                            # chat-app server: files embedded, /api forwarded

crates/sesh-gateway-core/src/
├── signin/                           # NEW: passwords, passkeys, first links, sign-ins
│   ├── mod.rs
│   ├── password.rs
│   ├── passkey.rs
│   ├── links.rs
│   └── tests.rs
├── chats/                            # REPLACES chats.rs: the core keeps chats in the folder
│   ├── mod.rs                        # list, open, name, delete, main chat
│   ├── files.rs                      # chats/<y>/<m>/<date-id>/NNN.md (spec 122 layout)
│   └── tests.rs
├── relay/                            # REWRITTEN: /api routes (contracts/app-api.md)
│   ├── mod.rs
│   ├── stream.rs                     # reply as server-sent events
│   ├── events.rs                     # per-person event stream
│   └── tests.rs
├── answers.rs                        # press counts from the signed-in page
├── runs/post.rs                      # writes a result into the main chat through chats/
├── refs.rs                           # Shelf (Open WebUI) removed; uploads to blobs
├── cards/routes.rs                   # frame-ancestors: the chat app's origins
├── cards/model/card.js               # posts sesh:height and sesh:answer
├── seams/webui.rs, seams/webui/      # DELETED
└── notify.rs                         # links open the chat app

crates/sesh-core/src/                 # users file without webui_id/email link;
                                      # [gateway] app_origins; layout: app nets
crates/sesh-cli/src/                  # webui.rs, doctor/webui.rs DELETED;
                                      # user add/link print first sign-in links;
                                      # up and secrets lose Open WebUI; doctor checks app
crates/features/past_chats/           # keeps index and read; check.rs DELETED
crates/sesh-stub-llm/src/fakes/webui.rs  # DELETED
deploy/compose.yaml                   # open-webui, webui-port, redis-openwebui,
                                      # openwebui DB/role DELETED; chat-app ADDED
deploy/webui/                         # DELETED (custom.css moves to deploy/app/theme.css)
docs/decisions/0117-*.md              # ADR 0117
.specify/memory/constitution.md       # IV and Languages amended, 4.2.0
```

**Structure Decision**: one new top-level folder, `app/`, holds the
page and nothing else, because it is neither a crate nor an untrusted
runtime: it is files the chat app's server embeds at build time
(`include_dir`-style, through a `build.rs`-free `include_bytes!` table
the server generates from a fixed list, research R9). The server itself
is a command of the existing program (`sesh-gateway app`), like
`forward`, so it adds no crate and no image.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|-----------|------------|-------------------------------------|
| VIII: building a chat app where an adopted one existed | The owner's decision (2026-12-26, "We're going to scrap open webui"), after the ten-minute link wait and the confirm window on every card press, both caused by Open WebUI owning accounts and the chat | Keeping Open WebUI and patching around it: its accounts, its chat store, its confirm dialog and its ways out (pinned off one by one in `webui::PINS`, 30 switches) stay; every upgrade adds switches to check |
| A JavaScript page in the person's browser | A chat app runs in a browser | A server-drawn page with no script can't stream a reply, show thinking or swipe for times |
| A second listener path into the gateway (`/api` beside the agents' MCP) | The chat listener already exists for Open WebUI; it is rewritten, not added | — |
