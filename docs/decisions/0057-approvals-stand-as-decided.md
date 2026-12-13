# 0057. Approvals stand as decided

- **Status**: Proposed
- **Date**: 2026-12-13
- **Feature**: specs/059-approval-fixes
- **Supersedes / Amends**: L-APR-046 (the rule is still checked first, but saved with the decision)

## Context

The threat model found three gaps in how an ask is decided (F21, F29):
an Always allow's rule was saved before the decision's compare-and-set,
an approved call skipped its change's check, and identical calls at the
same moment could each ask.

## Decision

1. A rule chosen while answering is saved in the decision's transaction.
2. An approved call meets its change's check again before it runs.
3. A unique index allows one pending ask per owner, agent and identity;
   the call that loses holds on the other's ask.

## Consequences

- A check can now refuse a call the person said yes to; the ask settles as
  refused and the agent is told, as with any refusal.
- The "rule made" audit row is written before the decision's; if the
  decision's row then fails, both roll back but the first row stays.
- F6 and the rest of F21 and F29 are open (specs/059).
