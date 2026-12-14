# Spec: Approvals and access

- **Feature**: 070-approvals-access
- **Date**: 2026-12-13
- **Threat model**: findings F6, F21, F28, F29, F31, F32
- **Decision**: ADR 0068

## Why

The threat model found that an ask could be decided by whoever held
its link, not only by the signed-in person (F6); that standing rules
could widen to a whole public suffix and lasted for good (F21); that a
`library` search read kinds an agent wasn't granted, Paperless tags were
looked up across owners, and a user named `sesh` would share the
install's owner (F28); that one person's agents each had their own ask
limits and every ask rang through quiet hours (F29); that a Google
consent wasn't bound to the browser that gave it (F31);
and that an ask's status page needed no secret, the audit kept name
fields, and every SearXNG default engine saw each query (F32).

## User stories

1. As a person, only I, signed in to my own chat, can answer my asks:
   a leaked card link, ntfy alert or chat export decides nothing.
2. As a person, a rule I make covers one site's subdomains at most,
   never a public suffix's, and lapses after 90 days.
3. As a person, my agents can't read what they aren't granted, and my
   documents' tags are mine.
4. As a person, my agents together can ask me only so often, and at
   night only one ask wakes me.
5. As a person, a Google account connects only from the browser that
   started it; which account I sign in with is mine to choose.
6. As a person, nothing outside the chat learns who is asked what.

## Requirements

- FR-001 An ask has no secret. A press on its card gives the core's
  words for the answer and a one-use code (in memory, ten minutes at
  most, replaced by a newer press); Open WebUI confirms and sends them
  in the person's chat.
- FR-002 The answer counts only when the relay receives the code under
  Open WebUI's signed user header for the account linked to the ask's
  owner. Any other code is refused in fixed words, and audited. The
  words and the gateway's reply never reach the agent, now or later in
  the chat's history.
- FR-003 An ask's ntfy alert names the agent and the action and opens
  the ask's chat (or the chats); it carries no secret and no card.
- FR-004 A rule's site widens to `*.<name>` only below a public suffix
  of the public-suffix list built into the gateway, and never for an IP
  address; a rule value `*.<public suffix>` is refused.
- FR-005 Every new rule lapses: when chosen, else 90 days after it is
  made. The card says so.
- FR-006 A search of every kind by an agent reads only the kinds of its
  granted features.
- FR-007 Paperless tags are looked up and matched by the owner's
  Paperless user.
- FR-008 `sesh` (the install's own owner) is a reserved user name.
- FR-009 Ask limits (pending, per hour) count the person's asks, from
  any of their agents.
- FR-010 In quiet hours the first ask rings through them; later asks
  wait with the rest and are counted in the summary after them.
- FR-011 A consent window's first address sets a one-use cookie
  (HttpOnly, SameSite=Lax, path `/grant/back`); the authority's answer
  without it stores nothing.
- FR-012 A consent asks only for the feature's own scopes. Which
  account consents is not checked: the person typed their own client
  and pressed Connect, both deliberate steps, so signing in with
  another account is their choice (F31's wrong-account case, accepted
  by the owner's decision of 2026-12-13).
- FR-013 An ask's status page is `/status/<id>/<token>`, the token an
  HMAC of the id under a key drawn at start; a wrong token is 404. It
  names the agent, never the person.
- FR-014 The audit keeps a `name` field as a 12-character hash.
- FR-015 SearXNG asks only the engines `[searxng] engines` in
  `sesh.toml` names (1 to 20), by default DuckDuckGo, Brave and
  Wikipedia, and turns each on, even one it ships disabled or inactive.
  A name the pinned SearXNG doesn't ship is refused, with where the
  names are listed (`deploy/searxng/engines.txt`, written from the
  pinned image, and SearXNG's own engine list). SearXNG's settings carry
  sesh's project page as the contact Wikipedia and Wikidata require.

## Kept, and why

- Saving a rule inside the deciding transaction, the asks' unique index
  and checks re-run before an approved call: already on main.
- A separate database role for all-owner sweeps (F28): it needs a second
  login, secret, pool and compose service, which is the stack's area
  and a larger change; left for its own spec.
- The status token's key is in memory: after a restart an old address
  is 404, as an ask's answer code is. A code is forgotten too: the
  person presses again.
- The name hash has no key: it hides a name from a casual read, not
  from someone who guesses it.
- ntfy.sh still sees an alert's timing for iOS wake-ups; the alert
  holds nothing else. Nominatim stays as it is.

## Not checked here

A real Open WebUI's confirm dialog and a real Google consent: the unit
tests use the relay with a signed header and a fake authority; the stack
tests and the eval take the answer through the test stack's admin port
(`/admin/test/asks`, `/admin/test/answer`), which a household's gateway
doesn't serve.
