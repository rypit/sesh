# 0069. The person says yes to what lasts or leaves, and the card says what it is

- **Status**: Proposed
- **Date**: 2026-12-13
- **Feature**: specs/071-asks-and-cards
- **Supersedes / Amends**: amends 0045 (a send with a file is never
  answered by a standing rule; a draft with a file or a thread asks);
  completes 0060's two left-out asks

## Context

The threat model found that text an agent read could reach lasting or
outgoing places without the person seeing it: the profile, given to
every agent on every turn (F8); a goal, which runs unwatched until it
ends (F9); a mail with a file attached, which a standing rule could send
and a draft could leave unasked (F16). It also found cards that didn't
say what they were about: a calendar change named only an event id
(F17), a document's edit didn't say whose document it is (F19), and a
long quoted value scrolled with nothing saying so (F20). The owner
decided (2, 3) that these ask.

## Decision

1. In a chat, an agent's `memory.remember` with the profile mark, or one
   restating a profile fact, and its `memory.forget` of a profile fact,
   ask the person; the card shows the fact whole and the fact it
   replaces. Outside a chat, ADR 0060 holds.
2. The runtime gives the model the gateway's context block at the start
   of the latest user turn, under its untrusted heading, never as system
   instructions. The eval harness does the same.
3. `goal.start` asks every time, its title and request on the card, and
   no standing rule answers it. What can't run is refused first.
4. A change may declare `Ask::RuleIf`: it asks every time, and a standing
   rule answers only a call its gate passes; for any other call the card
   offers no rule. A rule that refuses still refuses.
   `google_mail.send` uses it: a mail with a file attached always asks.
   `google_mail.draft` with a file or a `reply_to` asks; a plain draft
   doesn't.
5. The calendar's change, remove and answer cards read the event as the
   person when drawn: title, when, organizer, the people on it. A change
   says that anyone invited sees its notes and meeting link.
6. A document's edit card adds the owner Drive names.
7. A quoted value over 1,000 characters or 20 lines says, above its box,
   how long it is and that the box scrolls.

## Consequences

- More asks in a chat: the profile, goals, mails with files, some
  drafts. Plain facts and plain drafts stay unasked.
- The card reads the calendar and Drive as the person when drawn; if
  that read fails, the card says so, as any `about` does.
- Left for decisions: flagging calendar guests outside the person's
  contacts (another feature's data); the owner and sharing on Sheets and
  Slides edits, and refusing edits to files the person doesn't own
  (only Drive says who owns a file); Drive's sharing on a Docs card (the
  hosted server's metadata carries no sharing field sesh maps).
