# Spec: Calendar cards mark invitees who aren't contacts

- **Feature**: 088-invitees-not-in-contacts
- **Date**: 2026-12-15
- **Issue**: #194 ([rypit/sesh#194](https://github.com/rypit/sesh/issues/194)),
  a follow-up of the threat model (#162, finding F17)
- **Decision**: ADR 0084 (a new core question, `cx.known`, which a
  feature that keeps the person's contacts answers; amends ADR 0043's
  feature declaration with `knows`)
- **Builds on**: specs/039 (Calendar), specs/043 (Contacts), specs/071
  (a Calendar change card names the event and its people)

## Why

A Calendar change card names the event, its organizer and its people
(specs/071), and every invitee, but nothing tells the person that an
address is someone they have never dealt with. Inviting an outsider to
an existing event shows them its notes and meeting link.

The person decided (comment on #194): show invitees by default; if
contacts is also enabled and an invitee isn't one of them, mark that
invitee.

## What the person sees

1. Every add and change card lists the people invited, as before.
2. When the agent also has Google Contacts and the person has connected
   it, the card has a "Not in your contacts" row naming each invitee who
   isn't one. When all are contacts, there's no such row.
3. Without Contacts, or when Contacts can't answer, the card is as
   before, with no row.

## Requirements

- FR-001 A feature may declare `knows`: it keeps the person's contacts
  and answers, for the core, which of some addresses are among them, one
  yes or no each, nothing else of a contact.
- FR-002 `cx.known(addresses)` asks the first feature the `Cx`'s agent is
  granted that declares `knows`, with a `Cx` of that feature as the core,
  for the same owner, in a transaction rolled back after. At most 8
  addresses a question. `None` with no agent, no such feature or any
  failure. A feature names no other; no grant crosses features.
- FR-003 `google_contacts` declares `knows`: each address searched for by
  itself with the person's own grant, known only where a contact's own
  address is it exactly, case aside.
- FR-004 `google_calendar.add` and `.change` cards add a "Not in your
  contacts" row naming each invitee who isn't a contact, when `cx.known`
  answers and someone isn't one.
- FR-005 Only the people being invited are asked about.
- FR-006 Without an answer the card still shows every invitee, unmarked.
- FR-007 An ask's card shows at most five rows of what it is about (was
  four), so a change card keeps the event, its time, organizer and
  people and adds the row.
