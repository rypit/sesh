# 0060. A run nobody watches leaves the profile alone

- **Status**: Proposed
- **Date**: 2026-12-13
- **Feature**: specs/062-unattended-memory
- **Supersedes / Amends**: none

## Context

The threat model (F8) found that text read in a schedule's or a goal's
run could reach the profile, which goes in on every turn of every agent
the person has, and so persist an injected instruction.

## Decision

An agent's call from a schedule's or a goal's run may add facts outside
the profile and forget those, but never sets the profile mark, restates
a profile fact or forgets one. The person (on the card), the operator
and chat runs are unchanged.

## Consequences

- A scheduled run can still remember what it found; the person or a
  later chat can put it in the profile.
- A chat run can still change the profile unasked; asking there is left
  for the person's decision, as is asking before a goal starts (F9).
