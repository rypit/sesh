# Spec: An ask made outside a chat says which goal or schedule made it

- **Feature**: 091-asks-outside-a-chat
- **Date**: 2026-12-15
- **Issue**: #193 ([rypit/sesh#193](https://github.com/rypit/sesh/issues/193)),
  a follow-up of the threat model (#162, finding F9)
- **Decision**: ADR 0087 (a run source names what it runs for an ask's
  card; amends ADR 0043's `RunSource`)
- **Builds on**: specs/037 (asks and runs), specs/074 (the sites a chat
  or run opened)

## Why

A goal's or a schedule's run works with nobody watching. When it wants
something that needs the person's yes, such as a site it hasn't opened,
it ends waiting and the person gets the ask away from any chat. The card
named the agent and what it wanted, but not which goal or schedule wanted
it, nor where the agent was when it did. A yes given that way is easy to
give without knowing why.

The person weighed three ways (comment on #193): keep asking as now,
refuse a new site outright unless a rule allows it, or keep asking with
more context. They chose more context.

## What the person sees

1. An ask that a goal's or a schedule's run made says, under its
   question, that the agent asked while working on its own, outside any
   chat, and names the goal ("Your goal") or the schedule ("Your
   schedule") first among what the ask is about.
2. If that goal or schedule is gone by the time they look, the row says
   "No longer there".
3. An ask to open or read a site shows the last site the agent opened in
   that chat or run before it ("Last site opened"); none when it hasn't
   opened one yet.
4. A chat's ask is as before, but for the last site.

## Requirements

- FR-001 An ask's card, while pending, says when the run that asked is
  a goal's or a schedule's (an answer's follow-up run counts as its
  first run's kind), in fixed words under the question.
- FR-002 It names that goal or schedule as the first fact, under "Your
  goal" or "Your schedule", the name as outside text. The name comes from
  the feature whose source made the run due, read as the person in a
  transaction rolled back after. The core never reads it.
- FR-003 A chat's ask says neither.
- FR-004 `browser.open` and `browser.read` asks show "Last site opened":
  the host the agent last opened or read in the asking chat or run, kept
  as `browser_chat_sites` keeps the sites (its `at` now moves to the
  newest open). The ask's `about` is read in the asking run.
- FR-005 The new-site notes say "in this chat or run".
- FR-006 The gallery draws an ask made in a goal (`core/ask-in-goal`),
  and the conformance walk draws every sample that way too, with hostile
  text in the goal's name.

## Out of scope

- Refusing a new site in a run that isn't a chat (the stricter option on
  #193; not chosen).
- Collecting a goal's likely asks before it starts (a dry run). The
  person asked for this separately; it gets its own spec.
