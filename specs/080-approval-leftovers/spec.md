# Spec: What is left of the approvals' threat model

- **Feature**: 080-approval-leftovers
- **Date**: 2026-12-15
- **Threat model**: Part of #162; findings F6 (approval links work for
  whoever holds them) and F32 (small leaks), as left after #163
- **Decision**: ADR 0077
- **Builds on**: specs/070 (ADR 0068), specs/049 (the live view)

## Why

specs/070 made an ask's card decide nothing by itself: a press gives
words that count only once the person's signed-in chat sends them
(ADR 0068). Five gaps were left around it.

- **A service's own confirmation** (specs/039 FR-010b) was still decided
  by the press: whoever held its card's link answered the service for
  the person (F6).
- **The live view's grant** moved its expiry on with every use, with no
  end: a link kept in use never lapsed. And the socket took the window's
  own word, `"control": true`, for being the larger window: whoever held
  the small view's link could take the browser over (F6).
- **A card that opens another** issued a fresh grant for each press,
  with no limit: one link could mint grants without end (F32).
- **The relay's model list** (`/agent/<agent>/v1/models`) needed nothing
  of Open WebUI: anything on the chat network reached any agent's
  runtime and learned which agents have one (F32).
- **Open WebUI's signed header** was taken with any expiry: a token
  signed to last a year, or kept from long ago, was as good as a fresh
  one (F6).

## What the person sees

1. A service's confirmation card works as an ask's: pressing Allow or
   Don't allow puts the answer in their chat, Open WebUI asks them to
   confirm, and only then does it count.
2. The live view's "Open" opens the larger window as before; the window
   has a link of its own, good for that one window.
3. Nothing else changes for them.

## Requirements

- FR-001 A press on a confirmation's card decides nothing. It keeps the
  answer (allow or don't) under a one-use code, as an ask's press does
  (ADR 0068 d1), and gives the core's words and the code for the chat.
  The answer counts only when the relay receives them under Open WebUI's
  signed header for the account linked to the confirmation's owner.
  Pressing on a confirmation already answered or expired is refused as
  before (409, 410).
- FR-002 A live view's grant moves its expiry on with each use, but
  never past `LIVE_MAX_SECS` (twelve hours) after it was issued, or
  `Settings::live_secs` after, if that is longer.
- FR-003 Only a control grant takes the browser over. The small view's
  "Open" is a press (`act`, verb `open`) that issues one: bound to the
  same person, agent and session, marked as control, good for one
  socket, and itself under FR-002. The socket decides control from the
  grant alone and ignores what the window says. A control grant issues
  no other.
- FR-004 One grant opens at most `OPENS_MAX` (twenty) other cards with
  an `opens` button; past that the press is refused (429) and the person
  asks their agent to show the card again. Each grant issued this way
  records the grant that opened it.
- FR-005 The relay's model list answers only a request carrying Open
  WebUI's signed user header that verifies (FR-006): anything else is
  404, as for an agent that doesn't exist, and reaches no runtime.
- FR-006 Open WebUI's signed header must carry `iat`. It is refused when
  `exp - iat` or `now - iat` is more than `USER_JWT_MAX_SECS` (600
  seconds), or `iat` is more than `USER_JWT_SKEW_SECS` (60 seconds)
  ahead of now. Open WebUI v0.14 signs `iat` = now and `exp` = now + 300
  (`FORWARD_USER_INFO_HEADER_JWT_EXPIRES_SECONDS`, default 300), so the
  bound leaves it twice its default.

## Kept, and why

- **A list card's "press again".** A card whose button runs an action
  again (a list's refresh, a row's action) may be pressed as often as
  the person likes: each press runs as the person through the kernel,
  scoped to the grant's owner (forced row-level security), audited, and
  gated where the action asks. FR-004 caps only what mints grants.
- **The small view's link still opens the larger window.** A control
  grant is issued to whoever holds the small view's link, as the window
  was before. What changes is that control is the grant's, recorded and
  audited when issued, and good for one window, never the window's
  claim. Asking the signed-in chat before every takeover (as an ask)
  would add a round trip through the chat to "Open"; that is left for
  the owner's decision.
- **A grant can't be reused.** The core keeps only a grant's hash, so
  it can't hand an opened card's link out again: FR-004 caps instead.
- **The model list answers every signed account, for every agent.**
  Open WebUI keeps one model list for all its accounts: each listing
  replaces it with what that account's requests returned, and a chat
  finds its model in it. Answering 404 for another person's agent would
  drop that agent from the list whenever someone else listed last, and
  its owner's chats would fail ("Model not found") until they listed
  again; the admin account, which is no one's (ADR 0067), would drop
  every agent. The model list names only the agent's id, which the
  address already carries, and who may see a model is Open WebUI's
  access grants (specs/024). A chat is still refused to anyone but the
  owner (`chat_access`).
- **A refused model list is not audited.** Open WebUI asks for it on
  every page load; a request with no good header comes from nothing that
  chats.

## Not checked here

A real Open WebUI's confirm dialog, its model list and its token, and a
real browser opening the larger window: the unit tests take the relay
with a signed header, and the stack tests answer a confirmation through
the test stack's admin port, as they do an ask (specs/070). The stack
tests were updated, not run here.
