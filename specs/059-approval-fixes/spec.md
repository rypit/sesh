# Spec: Approvals stand as decided

- **Feature**: 059-approval-fixes
- **Date**: 2026-12-13
- **Threat model**: findings F21 and F29 (approvals group, the parts that need no decision); F6 is left for a decision
- **Decision**: ADR 0057

## Why

- **F21.** "Always allow" saved its standing rule before the decision's
  compare-and-set, so an Always allow that lost to a "No" answered at the
  same moment still left a rule behind.
- **F29.** An approved call ran without its change's own check, though
  what the check found when the person was asked may have changed by the
  time they said yes. Two identical calls made at the same moment could
  each ask the person.

## What changes

1. A standing rule chosen while answering is checked against the ask's
   offer first, and saved in the decision's transaction, after its
   compare-and-set: it stands only if that answer won and both audit rows
   were written.
2. The stored call of an approved ask meets its change's check again
   before it runs; a refusal there settles it as refused.
3. One pending ask an identical call: a unique index on the owner, agent
   and call identity of pending asks; the call that loses the insert
   holds on the ask that won.

## Requirements

- FR-001 No standing rule from an answer whose decision lost.
- FR-002 An approved call runs only if its check passes at that moment.
- FR-003 At most one pending ask per owner, agent and identity.

## Left for later

- F6 (approval links are bearer tokens): requiring a signed-in session or
  a passkey to decide changes how the person approves from a phone
  notification, so it waits for the person's choice.
- F21's other parts: a public-suffix check on `*.host` rules (needs a
  public-suffix list as a new dependency) and a default expiry for
  standing rules (a product choice).
- F29's other parts: per-owner ask limits and a quiet-hours digest.
