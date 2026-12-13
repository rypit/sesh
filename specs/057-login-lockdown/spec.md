# Spec: A stored login fills only a plain sign-in on its own site

- **Feature**: 057-login-lockdown
- **Date**: 2026-12-13
- **Threat model**: findings F4 and F5 (logins group); F3 is left for a decision
- **Decision**: ADR 0055
- **Builds on**: specs/056 (the browser holds what a page sends)

## Why

- **F4.** A stored login and its live code filled on any subdomain of the
  site, though a subdomain can be anyone's (a user's page on a hosting
  site). The form could send elsewhere. And the first login was approved
  for later even when it failed.
- **F5.** `browser.login` sent any form with a password field, so a page
  asking for the password to confirm a change (close the account, change
  the email, approve a device) passed with no yes. The code and user
  fields were found anywhere on the page.

## What changes

1. A login fills only when the page's host is the login's site itself.
2. The form must send to that same host, or nothing is filled.
3. Only a plain sign-in is sent from `browser.login`: one form with a
   user name, one password, and nothing else to fill but a code or a box.
   Any other form with a password is filled but not sent; the agent is
   told to send it with `browser.submit`, which asks the person and shows
   the button.
4. The user and code fields come from the password's own form.
5. A first login is approved for later only once a login there worked.

## Requirements

- FR-001 `on_site` matches the host exactly (scheme rules as before).
- FR-002 `login_fields` gives `action`, the host the form sends to, and
  `plain`; a different host is refused before anything is filled.
- FR-003 A form that isn't plain is filled and not sent; the reply says
  so; nothing is approved.
- FR-004 `browser_sites` gets its row only when the login worked.

## Left for a decision (F3)

The agent can still have the login card put up for any host. The threat
model suggests offering it only for sites the person registered (the
operator's `sesh browser add_login`), with a new-site warning and no code
key field when the agent asked. That changes how a person first gives a
login, so it waits for the person's choice.

Decided 2026-12-13: the card stays open to any site, with a warning
(specs/061, ADR 0059).
