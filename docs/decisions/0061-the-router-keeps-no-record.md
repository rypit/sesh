# 0061. The router keeps no record and shows no admin page

- **Status**: Proposed
- **Date**: 2026-12-13
- **Feature**: specs/063-router-records
- **Supersedes / Amends**: none

## Context

The threat model (F23) found LiteLLM at its defaults: it logs each
call's request and reply, and each error, to its database, and serves
an admin page on its port. sesh stores no conversations, but the router
did.

## Decision

The rendered config turns off LiteLLM's spend and error logs, and the
router's environment turns off its admin page, in the household stack
and the eval project alike.

## Consequences

- The router's database holds keys and settings, not conversations, so
  a copy of it (or a backup) carries none.
- LiteLLM's per-key spend figures are gone; sesh never used them.
- Limiting each key's paths and refusing remote images are left for a
  later decision.
