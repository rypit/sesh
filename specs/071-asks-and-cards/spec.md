# Spec: Asks the person decided on, and cards that name what they change

- **Feature**: 071-asks-and-cards
- **Date**: 2026-12-13
- **Threat model**: findings F8, F9, F16, F17, F19, F20 (the long value)
- **Decision**: ADR 0069; the owner's decisions 2 ("ask before the
  profile mark, before changing or forgetting a profile fact, and before
  goal.start, showing its request") and 3 ("mail asks whenever a file is
  attached; drafts with files or reply_to ask too")

## Why

An injected turn could put a fact in the profile, which every agent is
given on every turn, or rewrite or forget one there, unasked (F8); start
a goal that works for a day with nobody asked (F9); and mail out a
Paperless paper or a download to recipients a standing rule allowed, or
stage a draft with a file or in someone's thread (F16). Some cards asked
about a thing they didn't name: the calendar's change, remove and answer
cards showed only an id (F17), a document's edit card didn't say whose
it is (F19), and a long value scrolled in a box with nothing saying so
(F20).

## User stories

1. **The profile changes only on the person's yes.** In a chat, an
   agent's `memory.remember` asking for the profile, or restating a fact
   that is in it, asks the person first; so does `memory.forget` of a
   profile fact. The card shows the fact and, for a restatement or a
   forget, the profile fact it changes. A schedule's or a goal's run
   still never changes the profile (specs/062) and asks nobody about it.
   Facts outside the profile are saved and forgotten unasked, as before.
2. **The profile reaches the model as notes, not instructions.** The
   runtime gives the gateway's context block (the profile and what was
   recalled) to the model in the person's latest turn, under its
   untrusted heading, never in the system instructions.
3. **A goal starts on the person's yes.** `goal.start` asks every time,
   with the goal's title and its whole request on the card; no standing
   rule is offered.
4. **A file is never mailed unasked.** `google_mail.send` with a file
   attached asks even where a standing rule covers its recipients; the
   card offers no rule for it. `google_mail.draft` with a file, or with
   `reply_to`, asks, with the same card as a send's; a plain draft is
   left unasked.
5. **The calendar's cards name the event.** The change, remove and
   answer cards read the stored event as the person: its title, when it
   is, its organizer and the people on it.
6. **A document's edit card says whose it is.** The append and replace
   cards add the owner Drive names.
7. **A long value says it is long.** A quoted value longer than the box
   shows whole says how long it is and that it scrolls.

## Requirements

- FR-001 An agent's `memory.remember` with `profile` true, or restating a
  profile fact, asks in a chat run; never in another run.
- FR-002 An agent's `memory.forget` of a profile fact asks in a chat run;
  in another run it is refused as before.
- FR-003 The person's card and the operator's commands are unchanged.
- FR-004 The runtime sends the context block in the latest user message,
  not in `instructions`; with no user message, as a user message of its
  own.
- FR-005 `goal.start` asks always, showing title and request (quoted
  whole); no standing rule.
- FR-006 A change may declare that a standing rule answers only some of
  its calls (`Ask::RuleIf`): such a call always asks, and its card offers
  a rule only when one may answer it.
- FR-007 `google_mail.send` with files: no rule answers it.
- FR-008 `google_mail.draft` with files or `reply_to` asks, no rule.
- FR-009 `google_calendar` change, remove and respond asks carry what
  the event is (title, when, organizer, people), read as the person.
- FR-010 `google_docs` append and replace asks carry the owner, when
  Drive names one.
- FR-011 A quoted value over 1,000 characters or 20 lines is drawn with
  a warning saying its length and that it scrolls.

## Left out

- F8's "none in unattended runs" is specs/062's, already on main.
- F9's "no new hosts in unattended pieces": the browser's egress, another
  group's.
- F16's rate limit on plain drafts: a plain draft stays in the person's
  account; not in the owner's decision.
- F17's "flag guests outside known contacts": contacts are another
  feature's (`google_contacts`), and a feature names no other; it needs a
  decision on how the core would offer that lookup.
- F19 for Sheets and Slides: their servers don't say who owns a file;
  only Drive does, which only `google_docs` reaches (ADR 0047). Showing
  it there, and refusing edits to files the person doesn't own, need a
  decision.
- F19's sharing on a Docs card: the hosted server's file metadata, as
  sesh maps it, carries no sharing field; Google's own confirmation
  already says how widely a file is shared (ADR 0045 d9).
- F20's hidden characters and calendar addresses: done on main (ADR
  0058).
