# Research: Schedules

Started on 2026-12-01 against `main` after specs/021. R1 is done; the
other items are listed at the end and not started.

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
  row in `SECRETS`, kept in the secret store, never given to an agent.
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
  from one; the card then offers the main chat only. Not tested: how the
  header looks for a temporary chat.
- **Titles and suggestions.** After a reply, Open WebUI asked the task
  model for follow-up suggestions, as in any chat. sesh's task model is
  `agent-main`, so this is unchanged.

**Decision.** Approach A. The spec stands as written; nothing comes back
for a decision except the costs above, which need the household's yes
in the ADR.

## Still to research

- **R2.** How the gateway reaches Open WebUI: which network, and whether
  `layout.rs` needs a new row or the `chat` network already allows it.
- **R3.** How the gateway starts an agent turn itself: the runtime's
  ingress key, the request's shape, and marking it as a scheduled
  request.
- **R4.** Knowing that no chat turn is in progress (the relay), and
  queueing runs.
- **R5.** The approval card outside a reply stream: posting a card into
  a chat, and binding it to the owner's account.
- **R6.** The person's schedules page: how they are recognised on the
  approvals listener.
- **R7.** Fetching and fingerprinting a watched page: which browser
  path, what text, what is kept.
- **R8.** Time: the household's time zone, daylight saving, a clock the
  stack tests can move.
- **R9.** Storage, the schema step, backup and restore.
- **R10.** The connector's shape: methods, effects, policy rows, the
  fakes and `inject-schedule`; the stub's script for `agent_stack`.
- **R11.** Quiet hours and the notification queue.
- **R12.** How much of a long chat a reply sends to the model.
