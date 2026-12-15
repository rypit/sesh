# 0087. An ask made outside a chat says so

- **Status**: Proposed
- **Date**: 2026-12-15
- **Feature**: specs/091-asks-outside-a-chat
- **Supersedes / Amends**: ADR 0043 (a run source gains `named`)

## Context

A goal's or a schedule's run asks the person the way a chat's does, but
the person answers away from any chat (threat model F9, issue #193). The
card showed what the agent wanted and nothing of why. The person chose
to keep asking, with more context, over refusing new sites outright in
unattended runs.

## Decision

1. **The core says a run outside a chat asked.** An ask's card, while
   pending, says so under its question when the asking run's kind is a
   goal's or a schedule's.
2. **A run source names what it runs.** `RunSource::named(kind, id)`
   returns the name the person knows it by: a goal's title, a schedule's
   name. The core asks the feature whose source made the run due, as the
   person, in a transaction it rolls back, and draws the answer as
   outside text under "Your goal" or "Your schedule". It never reads it
   otherwise. `None` (gone, or unreadable) is drawn as "No longer there".
3. **An ask's `about` is read in the asking run.** The core gives the
   feature's `about` a `Cx` in the run that asked, so a feature can say
   what that run did before it.
4. **The browser shows the last site opened.** A new-site ask shows the
   host the agent last opened or read in that chat or run.

## Consequences

- Drawing a pending ask costs one more read of the run, and for a run
  outside a chat one read of the goal or schedule.
- The name shown is the goal's or schedule's as stored, which the agent
  may have worded; it is outside text and the person approved it when
  the goal or schedule was made.
- "Last site opened" is the host, not the page: the browser keeps hosts
  per chat or run, not addresses.

## Alternatives considered

- **Refuse a new site in a run outside a chat unless a standing rule
  allows it.** Safest, and the threat model's suggestion; the person
  chose not to, since a goal would stall on every site they hadn't
  thought of ahead.
- **Keep asking as before.** Leaves the yes uninformed.
- **Show the page the agent's browser is on.** The full address would
  say more, but a background run's session can be gone by the time the
  person looks, and in a chat the page moves on after the ask.
- **Have the core read the goal's or schedule's rows.** The core names
  no feature; the source answers for its own rows.
