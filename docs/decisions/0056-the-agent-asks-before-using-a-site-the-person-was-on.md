# 0056. The agent asks before using a site the person was on

- **Status**: Proposed
- **Date**: 2026-12-13
- **Feature**: specs/058-takeover-sites
- **Supersedes / Amends**: ADR 0050 (what the person signs in to in a takeover stays signed in for the agent); specs/049 FR-020

## Context

The threat model found that a sign-in the person makes while in control
(their mail, their bank) becomes the agent's standing access to that
site, in every later chat, with no further yes (F10). The suggested fix
was to list the sites after hand-back and ask which the agent may use.

## Decision

1. The browser keeps every host the page is on while the person drives
   it, in the agent's rows.
2. The agent's page calls are refused on such a site until `browser.open`
   asks the person about it, even in a chat that opened it before.
3. A yes, or a standing rule for the site, lets the agent use it; the
   other sites stay held.
4. Sign-ins are not cleared: the person usually takes over to sign in so
   the agent can carry on, and one yes is the price.

## Consequences

- After a takeover the agent opens the page again before it carries on:
  one ask per site the person was on.
- A site the person only browsed asks too; that's the safe side.
- Sign-ins on a sibling domain the person never visited aren't held.
