# 0068. Only the person's signed-in chat decides an ask

- **Status**: Proposed; amended by 0077 (d1: a service's confirmation is answered the same way), 0117
- **Date**: 2026-12-13
- **Feature**: specs/070-approvals-access
- **Supersedes / Amends**: amends ADR 0007, ADR 0016, ADR 0018 (the one-time approval link), ADR 0023 (standing rules), ADR 0045 d6 (a grant's consent)

## Context

The threat model found that an ask was decided by whoever held its
link or card secret (F6), with ntfy carrying that link; that standing
rules could widen to a public suffix and never lapsed (F21); that ask
limits were per agent and every ask rang through quiet hours (F29); that
a Google consent wasn't bound to its browser
(F31); and that an ask's status page, the audit's name fields and
SearXNG's many engines leaked who was asked what (F32). F28 adds that an
agent's search read ungranted kinds, Paperless tags were global, and a
user could be named `sesh`.

Open WebUI draws a card in a sandboxed frame with no origin, so a
cookie can't reach it; but it takes `input:prompt:submit` from its own
embeds, asks the person to confirm, and sends the text through the
relay with its signed user header.

## Decision

1. An ask has no secret. A press on its card keeps the answer under a
   one-use code in memory and hands Open WebUI the core's words with
   the code; the answer counts only when the relay receives them under
   the signed header for the ask's owner. The agent never sees them.
2. An ask's ntfy alert opens its chat. Always allow exists only on the
   card, so only from the signed-in chat.
3. A rule widens a site only below a public suffix (`psl`, built in),
   never an address; every rule lapses, after 90 days unless set.
4. Ask limits are the person's, across their agents. In quiet hours
   one ask rings; the rest wait for the summary.
5. A consent is bound to its window's browser by a one-use cookie.
   Which account consents is not checked: typing a client and pressing
   Connect are the person's own deliberate steps, so a consent with
   another of their accounts is theirs to choose.
6. The status page needs a token keyed by the gateway and names no
   person; the audit hashes `name`; SearXNG asks only the engines the
   operator names in `sesh.toml` (`[searxng] engines`, by default
   DuckDuckGo, Brave and Wikipedia), each turned on, and refuses a name
   its pinned image doesn't ship.
7. An agent's every-kind search reads only its granted features; Paperless
   tags are the owner's; `sesh` is a reserved user name.

## Consequences

- Answering takes one more tap: Open WebUI's confirm dialog. A card
  opened outside the chat can't answer.
- A gateway restart forgets pressed answers and status addresses.
- A consent with an account other than the person's own is accepted
  (F31's wrong-account case), by the owner's choice.
- The stack tests and the eval answer through the test stack's admin
  port, playing the chat; a household's gateway has no such route.
- A separate database role for all-owner sweeps is left for later.
- A new SearXNG image needs `scripts/searxng-engines.sh` run again; a
  test fails until the engine list names the pinned image.
- Wikipedia's requests carry sesh's project page as their contact, as
  Wikimedia requires; without one SearXNG doesn't load Wikipedia.
