# 0092. The connect card says how a client is made, and opens the authority's pages on the person's press

- **Status**: Proposed
- **Date**: 2026-12-18
- **Feature**: specs/096-google-setup-instructions
- **Supersedes / Amends**: amends ADR 0045 d7 (who makes a person's
  client, and what the connect card says of it) and ADR 0086 d4 (an
  outside address opens from a card other than the outside link's)

## Context

A Google feature needs a client the person has at Google, made by hand
in its Cloud console (ADR 0045 d7). sesh said three sentences of how,
in the README. The connect card said to ask whoever runs sesh, and
showed a form. It didn't show the one address that has to be pasted at
Google, name the page that makes the client, say what must be turned
on, or say anything of the error pages Google shows in place of its
question. The owner asked for the instructions to be in the feature
itself, with links where they help.

Google's documentation, read on 2026-12-18 (specs/096 research.md),
has a quick setup page that makes a web client for the account that is
signed in, in one step, and turns the Workspace services on. A client
made there works for that account only.

Two rules of sesh's stand in the way of simply linking it. A card
carries no link (specs/035 FR-022): the only outside address a card
opens is the one on the outside link's page, after a press (ADR 0086
d4). And Google's addresses are each held by one module (constitution
VIII, ADR 0045 d5).

## Decision

1. **An authority declares how a client is made there** (`Setup`, on
   `Authority`): its name, the page that makes a client, the steps on
   it, its name for the box the redirect address goes in, what a
   client made another way must be, the page listing a person's
   clients, the page that turns services on, the errors its consent
   page shows with a fix for each, what a refused call usually means,
   what it sends back in place of a code, and what it takes as a
   redirect address. Google's is in `core/seams/oauth.rs`, which
   already holds Google's OAuth addresses and is the only module that
   may hold the console's.
2. **A feature declares what it needs turned on** (`Grant::services`),
   by the authority's ids, beside the host it already holds. The six
   Google features each name their MCP service and product API, and
   Drive's where they ask Drive.
3. **The connect card draws the setup, and stays the core's.** It
   names no vendor: every word is the core's, the authority's or the
   feature's declared service. With no setup declared it is as it was.
4. **The person makes their own client.** The card's steps are for the
   person at the card, signed in to the Google account sesh is to use.
   ADR 0045 d7 said the operator makes it and hands the two values
   over; Google's quick setup makes a client for the signed-in account
   only, so that is now the other way, said in one closed section. The
   client is still one a person and an authority, typed once.
5. **An authority's page opens by a button, never a link.** A new
   target, `Target::Beside`: the press goes to the card's handler, is
   audited by owner and feature, and is answered with the address; the
   card's script opens it in a tab of its own, with no referrer and no
   opener, also when the card is the person's own page, so the steps
   stay in front of them. The address is the seam's constant, followed
   for turning on by the feature's declared ids. Nothing an agent
   wrote, a person typed or the gateway read from outside is ever part
   of it. The frame check is unchanged: a card still holds no `<a>`.
6. **The gateway reaches none of these pages.** They are opened by the
   person's browser. The console's host is a marker of the OAuth
   seam's row in the component map, so no other module can hold it.
7. **The install's own address is shown, and checked.** The redirect
   address a client must list is what the consent sends
   (`<approvals_base_url>/grant/back`). It is the operator's setting,
   so it is drawn as outside text. An authority declares what it takes
   as one (`Redirects`); when this install's wouldn't be taken, the
   card says so first. An authority the operator moved isn't checked.
8. **What comes back from the authority is matched, never shown.**
   `/grant/back` reads `error` when no code came, against the names
   the setup declares; a token request's `error` picks one of three
   fixed answers. Neither value reaches a page, a log or the audit
   log.
9. **A refused call says where the fix is told.** A 401 or 403 from a
   service reached with a grant adds, where the authority declares a
   setup, that the person's connect page says what to check and how
   the operator prints its link. The connected card has that section.

## Alternatives

- **A page in `docs/`, or a longer README.** Not where the person is:
  someone at the card in a chat has neither. The README now points at
  the card.
- **The addresses as text to copy.** No rule of the card model is
  touched, but a person on a phone copies an address out of a chat
  frame to open a page that a press could open.
- **An `<a>` on the card.** The simplest link, and the card model's
  one rule against links gone for every card; the address would be in
  the page before any press.
- **`Target::Out` as it is.** It leaves the page when the card is the
  person's own page (right for an outside link's "Open it"), taking
  the steps and the address to paste away from the person following
  them.
- **Show the connect card in the chat when a service refuses a call.**
  The fix would be one tap from the refusal. It needs a new effect
  through the kernel, and a 403 is also an ordinary answer (a file the
  person can't open), so the card would appear where nothing is wrong
  with the setup. Left out; the refusal's words point at the card.
- **Check the client's project from sesh.** Google offers a client no
  way to ask what its project has turned on without more scopes and
  another API, which constitution VII and ADR 0045 d1 leave out.
- **A `sesh doctor` check of the redirect address.** Useful to an
  operator before anyone opens a card. The card already says it where
  it matters; left for a follow-up.
- **The words in each Google feature.** Six copies of one procedure;
  the one thing that differs a feature is what it needs turned on.

## Consequences

- The connect card is longer. Its trouble sections are closed until
  opened, and a feature at an authority with no setup sees no change.
- The words describe Google's pages as they were read on 2026-12-18.
  When Google renames a button the card is wrong until
  `GOOGLE_SETUP` is edited; nothing else holds those words. Nobody has
  followed them with a real account yet (specs/096 T014).
- A second kind of button opens an outside address. Both are answered
  by the core with an address no agent can influence; the principles
  test `only_the_core_opens_an_outside_address_from_a_card` holds the
  rule.
- `Grant` and `Authority` each gain a field every declaration fills.
