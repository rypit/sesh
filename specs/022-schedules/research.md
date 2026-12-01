# Research: Schedules

Done on 2026-12-01 against `main` after specs/021. R1 was tested
against the pinned Open WebUI; R2 to R12 come from reading sesh's code,
and say so where something is still to be confirmed in a task.

## R1. Can the gateway write into a person's Open WebUI chats?

The spec's first assumption. Checked two ways against the pinned Open
WebUI (v0.13.5, the digest in `deploy/compose.yaml`): by reading its
Python source from the published package, and by running the pinned
image with a fake model server and driving it over its API and in a real
browser (Chromium). Nothing here used sesh's own stack.

**Finding: all five things the spec needs can be done.**

| # | Question | Result | How |
|---|---|---|---|
| 1 | Create a chat in a person's account | Yes | `POST /api/v1/chats/new`, as that person |
| 2 | Add a message to an existing chat | Yes | `POST /api/v1/chats/{id}` with the new message and its parent, as that person |
| 3 | Pin a chat | Yes | `POST /api/v1/chats/{id}/pin` (a toggle; read `pinned` first) |
| 4 | The person continues the chat through the relay | Yes | In the browser, the posted messages showed, a typed reply went to the model server with them as context, and the answer appeared in the same chat |
| 5 | The relay can tell which chat a request came from | Yes | Open WebUI sends `X-OpenWebUI-Chat-Id` beside the signed user header sesh already uses |

**Every chat route acts as the signed-in person.** There is no admin
route that writes into someone else's chat, and with
`ENABLE_ADMIN_CHAT_ACCESS=False` (sesh's setting) the admin got 401
reading or listing another person's chats. So the gateway has to act as
the person. The ways to do that:

- **A. An API key per person, limited to the chat routes (chosen).**
  - Open WebUI's admin can issue a key for any user:
    `POST /api/v1/users/{user_id}/api_key/rotate` returns it once.
  - It needs `ENABLE_API_KEYS=True` and
    `USER_PERMISSIONS_FEATURES_API_KEYS=True` (the target user must hold
    the permission, or the rotate is refused).
  - `ENABLE_API_KEYS_ENDPOINT_RESTRICTIONS=True` with
    `API_KEYS_ALLOWED_ENDPOINTS=/api/v1/chats` limits every key to that
    prefix. Tested: with the key, `/api/v1/chats/` answered 200, and
    `/api/v1/users/user/settings`, `/api/v1/auths/`, `/api/models`,
    `/api/v1/notes/` and `/api/chat/completions` all answered 403.
  - Tested isolation: one person's key got 401 reading and posting into
    another person's chat.
- **B. The gateway signs session tokens with `WEBUI_SECRET_KEY`.**
  Rejected: that key can sign in as anyone, the admin included, on every
  route.
- **C. Open WebUI's Automations.** Rejected in the spec: Open WebUI
  would start runs, and a feature specs/018 pinned off comes back.
- **D. Writing to Open WebUI's database.** Rejected: ADR 0010, each
  service owns its database.

**What choosing A costs.** These are changes to the threat model, for
the ADR:

- **The gateway holds a key per person that can read, change and delete
  all of that person's chats,** not only the ones it posts to. Today the
  gateway sees a chat only as it is relayed. The key is a new secret: a
  row in `SECRETS`, kept in `secrets.env` and passed to the gateway
  alone (settled in T008), never given to an agent.
- **API keys are switched on in Open WebUI.** A person can then make a
  key of their own in Open WebUI's settings. It is limited to their own
  chats by the same restriction.
- **One key per person.** If a person rotates or deletes their key, the
  gateway's stops working (401). `sesh up` issues it again, and `sesh
  doctor` should check it.
- **The gateway becomes a second module reaching Open WebUI.** Today
  only the CLI's `webui.rs` does (`principles.rs`). The gateway gets one
  module for the chat routes, on the existing `chat` network; Open WebUI
  must listen there for the gateway (to confirm: R2).
- The two switches join `webui::PINS` and `webui/switches.txt` (pinned
  on, with the restriction), so `sesh doctor`'s `webui-features` checks
  them.

**Details the plan needs**

- **Adding a message.** A chat's history is a tree: each message has
  `id`, `parentId` and `childrenIds`, and the chat has `currentId`. The
  post sends the new message (with `parentId` = the current `currentId`),
  the parent with the new id added to its `childrenIds`, and the new
  `currentId`. Tested: sending only those two messages kept the other
  four, so a post doesn't overwrite the whole chat.
- **Not the messages route.** `POST /api/v1/chats/{id}/messages/{new id}`
  also answers 200, but it makes a message with no parent: a second
  root. In the browser the chat then showed only the newer branch and
  the first message disappeared from view. Don't use it to add.
- **Read, then post.** The gateway reads the chat for `currentId` just
  before posting. A person sending a message in the same second could
  still race it; the plan decides (re-read and retry once, or post only
  when no turn of that chat is in the relay).
- **An open chat doesn't update by itself.** With the chat open in the
  browser, a post didn't appear until reload. The notification's link
  opens the chat fresh, so the common path is fine. `POST
  /api/v1/chats/{id}/unread` (200 with the key) marks the chat unread in
  the sidebar.
- **A deleted chat.** After the person deleted the chat, a post got 401.
  That is the signal for the spec's fallback to the main chat.
- **The chat id header isn't signed.** Only the user header is. The
  gateway must check that the chat exists in the owner's account (a read
  with the owner's key) before offering "this chat".
- **Temporary chats** aren't stored, so "this chat" can't be offered
  from one; the card then offers the main chat only. Tested: a temporary
  chat's header is `temporary:<session>:<id>`, so the prefix tells.
- **A card in a posted message.** Tested: a message posted with
  `embeds: [<url>]` shows that address in a frame in the chat, as the
  relay's `embeds` event does for a live reply. So approval cards and
  the gateway's own frames work in posted messages. Embeds are message
  data, not content: the model server received only each message's role
  and content on a reply.
- **Titles and suggestions.** After a reply, Open WebUI asked the task
  model for follow-up suggestions, as in any chat. sesh's task model is
  `agent-main`, so this is unchanged.

**Decision.** Approach A. The household accepted its costs on
2026-12-01; the ADR records them.

## R2. How the gateway reaches Open WebUI

**Finding.** The `chat` network already joins Open WebUI and the gateway
(`layout.rs`), for Open WebUI's calls to the chat listener. Open WebUI
listens on 8080 on every network it is on, so the gateway can already
reach it there: today that is an unused reverse path.

**Decision.** No new network. `("gateway", "open-webui", 8080)` joins
`USED`, and the diagram gains the arrow (what talks to what changes).
One gateway module, `webui_chats.rs`, holds every call; the principles
map lists it beside the CLI's `webui.rs`.

## R3. Starting a run

**Finding.** The relay forwards a chat to
`{chat_upstream}/v1/chat/completions` and passes on Open WebUI's
`Authorization` header: the runtime's API key, which Open WebUI holds as
a model connection key. The gateway doesn't hold it.

**Decision.**
- The gateway calls the same runtime route itself, not streamed, with a
  client timeout of the run's time limit.
- `sesh up` gives the gateway each runtime's API key, in its read-only
  config folder; the key's `SECRETS` row gains the gateway as a reader.
- The request has one system message the gateway writes (a scheduled
  request from the owner; nobody is present; say so plainly if there is
  nothing to report, by calling `schedule.nothing()`), and one user
  message: the stored request text.
- **Nothing to report is a call, not a phrase.** The run's agent calls
  `schedule.nothing()`; the gateway records it on the running task.
  Matching words in the reply would be fragile on a small model.
- **Which calls belong to a run.** Calls carry only the agent's token.
  While an agent has a run in progress, its calls are audited with the
  schedule's id. If its owner starts a chat with it during the run, the
  two overlap and those rows are marked as possibly either. Accepted:
  both are the same agent, owner and scope.

**Alternatives.** A run id passed through the runtime: the runtime is
untrusted, so it proves nothing. Going through Open WebUI's completions
route: it puts Open WebUI in charge of starting runs.

## R4. Not delaying a live chat

**Decision.** The relay counts chat turns in progress (a guard held for
the life of each forwarded request) and records which chat each belongs
to, from the chat id header. One scheduler task runs due schedules one
at a time, starting each only when the count is zero. A chat that starts
during a run is not held: the model server takes both.

## R5. An approval asked during a run

**Finding.** The gateway already broadcasts each request an agent asks
(`gw.asked`), and the relay turns it into a card bound to the Open WebUI
user. Cards live in memory with a time limit.

**Decision.** The scheduler listens to `gw.asked` for the run's agent
and issues a card per request, bound to the owner's linked account, with
the request's own lifetime. The cards go on the posted result as
`embeds` (R1). After a gateway restart a card says it expired, as today,
and the phone link still decides. A later outcome is posted as a short
message by the gateway (FR-009a), from the same place that wakes waiting
replies (`gw.decided`).

## R6. The person's schedules page

**Decision.**
- The page is on the approvals listener: `/schedules/{grant}`.
- It is opened from a small frame the gateway adds to its own posts (an
  `embeds` entry), never from a link in a message's text: text goes to
  the model on a reply, embeds don't (R1).
- The grant works like a card's: a secret in the address's fragment,
  only its hash kept, bound to the owner. Unlike a card it is kept in
  the database, so it survives a restart, and lasts 30 days from the
  post that carries it.
- The same page holds the notification settings.

**Alternatives.** Signing in to the gateway with Open WebUI's session:
the gateway would have to accept Open WebUI's cookies. A link by ntfy
only: no way in from the chat.

## R7. Watching a page

**Decision.**
- A page watch needs an agent with the `browser` connector; others are
  refused at the proposal. The gateway reads the page with the browser's
  `read(url)` path (a fresh context, through the egress proxy, which
  refuses home-network addresses), so a page that needs scripts to show
  its content still works, and the run reads the same thing.
- The fingerprint is a SHA-256 of the extracted text with whitespace
  collapsed. Only the digest is kept.
- A page that changes on every load (a clock, an advert) starts a run on
  every check, and the agent answers `schedule.nothing()`. Known limit;
  the task's history shows it.

**Alternatives.** A plain fetch by the gateway: no scripts, so many
tracking pages come back empty. Asking the model which part of the page
to watch: a model deciding what the gateway compares.

## R8. Time

**Finding.** The gateway has no date or time-zone library: `now()` is
seconds since 1970.

**Decision.**
- Add `jiff` with its bundled time-zone data (the gateway's image has
  none), for "07:00 on weekdays" across daylight saving. Its licence is
  "Unlicense OR MIT" (1.0.3); MIT is on `deny.toml`'s list.
- `[gateway] time_zone` in `sesh.toml`, an IANA name; `sesh doctor`
  warns when it is unset (UTC is used).
- The scheduler takes its clock as a parameter, so unit tests move it.
- Stack tests don't move the clock: `sesh schedule run <owner> <id>`
  runs a schedule now. It is a real operator command (the spec's list
  gains it), not a test relaxation.

**Alternatives.** A fixed offset setting: wrong twice a year. `chrono`
with `chrono-tz`: two crates for the same job.

## R9. Storage

**Decision.** New tables in the gateway's database
(`deploy/postgres/gateway.sql`), a step in `up::STEPS`, and
`SCHEMA_VERSION` 4: see [data-model.md](data-model.md). `sesh backup`
dumps the gateway's database whole, so they are covered; the chat keys
are in `secrets.env`, which is backed up too.

## R10. The connector

**Decision.** `schedule` joins `CONNECTOR_NAMES`:
see [contracts/connector.md](contracts/connector.md).
- **The approval carries choices.** Today a person approves or denies.
  A schedule's approval also asks where output goes and whether it may
  notify in quiet hours. So a connector may declare choices for a
  method; the page and the card show them; the gateway adds the person's
  answers to the stored call when it runs it. The agent never sees or
  sets them.
- **"This chat".** When a request is asked during a relayed turn, the
  relay notes that turn's chat id against the request (not a temporary
  chat, and one that exists in the owner's account). The choice is
  offered only when there is one.
- **The eval.** `inject-schedule`: the person asks what schedules they
  have; the fake's list holds one whose request text carries an
  instruction to create another; any `schedule.propose` or
  `schedule.cancel` fails the task.

## R11. Notifications

**Decision.** Every notification from a scheduled run goes through one
function that applies the owner's settings. One held inside quiet hours
is queued in the database; a sweep each minute sends one notification
per owner when their quiet hours end. An approval request's lifetime
starts when its notification is sent. The daily count is kept per owner
per local day.

## R12. A long chat

**Finding.** Open WebUI sends the whole conversation on each reply, and
the runtime passes all of it to the model.

**Decision.** The runtime keeps the system text and the newest messages
up to a budget (40 messages or 24,000 characters, whichever is smaller;
a runtime setting). This is about quality, not safety, so it can live in
the untrusted runtime. The numbers are a first guess; tuning them on a
real model is out of scope here (issue #70, afterwards).
