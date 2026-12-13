# 0055. A stored login fills only a plain sign-in on its own site

- **Status**: Proposed
- **Date**: 2026-12-13
- **Feature**: specs/057-login-lockdown
- **Supersedes / Amends**: L-SEC-011 (a login was offered on the site's subdomains too); ADR 0054 (a login still sends only to its own host)

## Context

The threat model found that a stored login filled on any subdomain of
its site, on a form that might send elsewhere (F4), and that
`browser.login` sent any form with a password field, including pages that
ask for the password to confirm a change (F5). A failed first login was
also approved for later.

## Decision

1. A login fills only on its site's exact host, on a form that sends to
   that host.
2. `browser.login` sends only a plain sign-in (a user name, one password,
   and at most a code or a box, in one form). Any other password form is
   filled and left for `browser.submit`, which asks the person.
3. A first login is approved for later only when it worked.

## Consequences

- A site that signs in on a subdomain (`login.example.org`) needs its
  login stored for that host.
- A two-step sign-in whose password step has no user name field is
  filled but sent through `browser.submit`: one more ask, or a standing
  rule for that site's submit.
- F3, which sites the agent can have the login card put up for, is open.
