# 0084. The core asks who the person knows

- **Status**: Proposed
- **Date**: 2026-12-15
- **Feature**: specs/088-invitees-not-in-contacts
- **Supersedes / Amends**: ADR 0043 (a feature's declaration gains
  `knows`; the core gains `core/known.rs`)

## Context

A Calendar card names every invitee but can't say which are strangers:
only `google_contacts` reaches the person's contacts, and a feature
names no other (ADR 0043). Inviting an outsider shows them the event's
notes and meeting link (threat model F17, issue #194). The person
decided: show invitees always; when contacts is enabled too, mark the
ones who aren't contacts.

## Decision

1. **A feature that keeps contacts declares `knows`.** It answers, for
   each of up to eight addresses, whether it is one of the person's
   contacts: a yes or no, nothing else of a contact.
2. **A feature asks the core, `cx.known`.** The core asks the first
   feature the asking `Cx`'s agent is granted that declares `knows`,
   with a `Cx` of that feature as the core, for the same owner, in a
   transaction it rolls back. The answering feature reaches its service
   with its own grant; the asker gets only the yes or no for addresses
   it already had. Neither names the other.
3. **No answer is no mark.** With no agent on the `Cx`, no such feature
   granted, the person not connected, or any failure, `cx.known` is
   `None` and the asker shows what it would without it.
4. **Calendar marks invitees.** Add and change cards show a "Not in your
   contacts" row with each invitee who isn't one. An ask's card shows up
   to five rows of what it is about (was four).

## Consequences

- An add or change card with invitees costs a Contacts search per
  invitee (up to three requests each, with Google's warm-up), only when
  the agent has Contacts.
- Gmail's sends could use the same question later; not in this change.
- The answering feature's reads aren't audited, as a hook's aren't.

## Alternatives considered

- **Move the People API into a core seam (as Drive, ADR 0083) and give
  Calendar its own contacts scope.** No new core question, but every
  Calendar connection would ask for the person's contacts, even when
  they never enabled Contacts, against the person's "if contacts is also
  enabled".
- **Let Calendar use `google_contacts`' grant.** Against specs/042: one
  feature's grant gives another nothing.
- **A hook.** Hooks are moments of a run (before a turn, after a call),
  and their results are effects; this is a question with an answer, asked
  while a card is drawn.
- **Mark the invitee inline, in the "People invited" row.** Closer to
  "a label on that invitee", but that row is drawn from the call's
  arguments, which the about rows can't annotate; a separate row keeps
  fixed words out of outside text.
- **Refuse inviting a stranger.** Blocks ordinary invitations; the
  person chose a mark, not a refusal.
