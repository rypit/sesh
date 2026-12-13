# Spec: A warning on a login card for a new site

- **Feature**: 061-login-warning
- **Date**: 2026-12-13
- **Threat model**: finding F3 (logins group)
- **Decision**: ADR 0059

## Why

The agent can have the login card put up for any host it opened. A page
the agent was led to, at a look-alike address, can so ask the person for
a real login. The owner chose to keep the card open to any site, with a
warning, over offering it only for sites they registered.

## What changes

1. A card for a site with no login saved warns that the agent chose the
   site and that a look-alike address would get the password.
2. A card whose address has a label written as `xn--` (another
   alphabet) also says so.
3. A card for a saved login, and a used card, carry no warning.

## Requirements

- FR-001 Every login card for a site with no saved login carries the
  new-site warning.
- FR-002 Every unanswered login card with an `xn--` label carries the
  alphabet warning.

## Left for later

- Showing the registrable domain apart from the rest of the host needs a
  public-suffix list, a new dependency.
- Dropping the code key field on cards the agent asked for.
- The card screenshots (`make screenshots`) need Chromium to redraw.
