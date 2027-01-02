# 0077. A service's confirmation is answered in the signed-in chat; a takeover is a grant's

- **Status**: Proposed; amended by 0117, 0119 (d2: a live grant names its session)
- **Date**: 2026-12-15
- **Feature**: specs/080-approval-leftovers
- **Supersedes / Amends**: amends ADR 0045 d9 (a service's confirmation
  is answered on the core's card), ADR 0050 and ADR 0043 d12 (the live
  view's grant and its larger window), ADR 0068 (who decides)

## Context

ADR 0068 made an ask's card decide nothing by itself: its answer counts
only when the person's signed-in chat sends it. Part of #162's threat
model was left (F6, F32). A service's own confirmation, which repeats a
call at Google with the person's yes, was still decided by whoever held
its card's link. The live view's grant slid forward with every use,
without end, and its socket took the window's own `"control": true` as
the larger window's, so the small view's link could take the browser
over. A card's `opens` button minted a grant per press, without limit.
The relay's model list needed nothing of Open WebUI, and Open WebUI's
signed header was taken with any lifetime.

## Decision

1. A confirmation's press is an offered answer, as an ask's (ADR 0068
   d1): kept under a one-use code with the core's words, counting only
   when the relay receives them under the signed header for the
   confirmation's owner.
2. A live view's grant slides by `live_secs` and stops twelve hours
   after it was issued (`LIVE_MAX_SECS`), or `live_secs` if longer.
3. Control is a grant's, never a window's claim. The small view's
   "Open" issues a control grant (a `control` column on `card_grants`)
   for the same person, agent and session, good for one socket and under
   d2; only a socket opened with one may take over or send input. A
   control grant issues none.
4. A grant opens at most twenty cards through `opens` (`OPENS_MAX`);
   each grant so issued records the grant that opened it (`opened_by`).
   A button that runs an action may be pressed again, as before: the
   kernel scopes it to the grant's owner.
5. The relay's model list answers only a request with Open WebUI's
   signed header that verifies, for any account; else 404.
6. The signed header must carry `iat`; it is refused when `exp - iat`
   or its age is over 600 seconds (`USER_JWT_MAX_SECS`, twice Open
   WebUI's default lifetime of 300), or `iat` is over 60 seconds ahead.

## Consequences

- Answering a confirmation takes Open WebUI's confirm dialog, as an ask
  does; a confirmation's card opened outside the chat can't answer it.
- A live view used all day lapses after twelve hours; the agent's next
  session shows a new one.
- Whoever holds the small view's link can still ask for a control grant:
  the grant is recorded and audited, good for one window. Asking the
  signed-in chat before a takeover is left for the owner's decision.
- A larger window that reloads has spent its grant: the person presses
  "Open" again.
- The model list is not filtered by person: Open WebUI keeps one model
  list for all accounts, replaced by each account's listing, so a
  per-person answer would make other people's chats fail. Access to a
  model stays Open WebUI's access grants; a chat stays the owner's.
- An operator who sets Open WebUI's
  `FORWARD_USER_INFO_HEADER_JWT_EXPIRES_SECONDS` above 600 locks every
  chat out.
