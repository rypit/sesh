# Spec: A run nobody watches leaves the profile alone

- **Feature**: 062-unattended-memory
- **Date**: 2026-12-13
- **Threat model**: finding F8 (memory group, the part that needs no decision)
- **Decision**: ADR 0060

## Why

The profile goes in on every turn of every agent the person has. A
schedule's or a goal's run reads outside text (feeds, pages, mail) with
nobody watching, and could put a fact in the profile, rewrite one there
with a near-duplicate, or forget one. What it wrote would then steer
every later turn.

## What changes

In an agent's call from a schedule's or a goal's run:

1. `memory.remember` saves a new fact, but never into the profile; the
   reply says `profile_unattended`.
2. `memory.remember` that restates a profile fact is refused, nothing
   changed.
3. `memory.forget` of a profile fact is refused.

Chat runs, the person's card and the operator's commands are unchanged.

## Requirements

- FR-001 No profile mark set from a schedule's or a goal's run.
- FR-002 No profile fact's text changed or removed from one.
- FR-003 Facts outside the profile are saved and forgotten as before.

## Left for a decision

- Asking the person before the profile mark, and before an agent changes
  or forgets a profile fact in a chat (F8): a card on many turns.
- Asking before `goal.start` (F9), and keeping new sites out of a goal's
  pieces.
- Giving the profile to the model outside the system role.
