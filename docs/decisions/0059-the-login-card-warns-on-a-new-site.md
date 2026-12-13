# 0059. The login card warns on a new site

- **Status**: Proposed
- **Date**: 2026-12-13
- **Feature**: specs/061-login-warning
- **Supersedes / Amends**: none

## Context

The threat model (F3) found that the agent can have the login card put up
for any host it opened, so a look-alike page can ask the person for a
real login. Offering the card only for sites the person registered would
stop that, but changes how a person first gives a login.

## Decision

The owner chose to keep the card open to any site, with a warning: a card
for a site with no saved login says the agent chose it and that a
look-alike would get the password; an address in another alphabet
(`xn--`) says so too.

## Consequences

- The person can still give a first login from the card; they are the
  check against a look-alike.
- A warning can be read past; the card for a saved site carries none, so
  it stays rare enough to be noticed.
- The registrable domain is not yet shown apart (needs a public-suffix
  list) and the code key field stays.
