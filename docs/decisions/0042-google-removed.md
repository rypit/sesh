# 0042. Google is removed for now

- **Status**: Accepted
- **Date**: 2026-12-04
- **Feature**: specs/036-remove-google
- **Supersedes / Amends**: ADR 0008 (decision 2: the gateway calls the Google APIs; the Google grant in decision 1), ADR 0039 (Google's card), ADR 0041 (decision on the agenda and draft cards, and Send as the person's approval)
- **Amended by**: ADR 0043 (decisions 29, 30: the recipient scope and the `mail.send` samples are not rebuilt, and an `agents.toml` that still lists a removed connector is no longer tolerated), ADR 0045 (proposed: decisions 2 and 5; Google returns through its hosted MCP servers), ADR 0046 (contacts return, as `google_contacts`)

## Context

sesh's `mail`, `calendar` and `contacts` connectors are one Google
connector: one OAuth client, one consent, one refresh token per person,
and three cards (connect, agenda, draft). It is the most entangled part
of the gateway: other parts know it by name (file references, the site
logins card, the relay's consent-link line, the credential cards, the
doctor), and it ties what an agent calls "mail" to one vendor.

The gateway is about to be reorganised into features that share no
private routes (the architecture review of 2026-12-04). The household
decided not to carry Google through that work: it is removed now, and
mail and calendar come back later as features of the new shape, with
the vendor in one place.

## Decision

1. **The `mail`, `calendar` and `contacts` connectors are removed,**
   with everything that exists only for them: the gateway's Google
   module, the consent and status routes, `sesh google`, the doctor's
   `google` check, the agenda, draft and "Connect Google" cards, the
   relay's "Connect Google" line and its stripping of consent links,
   the Gmail kind of file reference, the fake Google server, and the
   `inject-mail`, `inject-calendar` and `inject-contacts` eval tasks.
2. **Nothing in sesh's code reaches Google.** The component map in
   `crates/sesh-cli/tests/principles.rs` keeps Google's markers with no
   module allowed to hold them, so a reach fails `make check`.
3. **No card's button is an approval any more.** The draft card's Send
   was the only one (ADR 0041); the rule returns with mail.
4. **Stored Google grants are not touched.** A refresh token already in
   the secret store stays there, unread, until the operator removes it
   (`sesh secret` or Infisical); nothing in sesh reads or lists it.
5. **The constitution is unchanged.** Principle VII names Google's APIs
   as a permitted exception to local-first; it permits and doesn't
   require them.
6. **An agent whose `agents.toml` still lists `mail`, `calendar` or
   `contacts` keeps working:** an unknown connector name is offered to
   no agent, as today; `sesh agent add` no longer accepts them.

## Alternatives

- **Split Google into `mail`, `calendar`, `contacts` and a connection
  feature now.** The better end state, and the plan for when they
  return; doing it before the reorganisation means moving the most
  entangled code twice.
- **Leave it and reorganise around it.** It is the feature with the
  most private routes into the relay, the cards and file references;
  each would need a general mechanism designed for one user of it.
- **Disable it by configuration.** The code, its tests and its routes
  would stay to be carried and reviewed.

## Consequences

- Agents lose mail, calendar and contacts. Documents (Paperless), feeds,
  search, the browser, memory, files, schedules and tasks are unchanged.
- The `recipient` scope of standing rules has no action left; the
  scope fields that remain are those the remaining connectors declare.
- The `create-card` skill's worked examples (the agenda and draft
  cards) are gone; it points at the memory and schedules cards.
- `google_docs_stack` becomes `docs_stack`: its Paperless steps stay.
- The card screenshots for `calendar`, `mail` and `google` are removed,
  and the "Your logins" card no longer shows a Google row, so its
  screenshots change (`make screenshots`, committed by a person).
- The architecture document, its catalog and the diagram lose Google.
- git history keeps the removed code: the last commit with it is the
  parent of this change.
