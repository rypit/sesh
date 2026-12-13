# Spec: The chat's admin account is no one's

- **Feature**: 069-webui-admin
- **Date**: 2026-12-13
- **Threat model**: finding F15
- **Decision**: ADR 0067

## Why

Open WebUI's admin can read every account's chats, settings and keys.
`sesh setup` made a new install's first person the admin, so one person
could see the others' chats, against ADR 0022 (every agent is one
person's and nothing is shared). Nothing checked that a person's account
wasn't an admin.

## What changes

- `sesh setup` no longer gives the first person's email to the admin
  account, and no longer asks for the name the chat shows for it. The
  admin keeps `sesh init`'s default email (`admin@sesh.local`) unless
  `sesh init --admin-email` names another.
- `sesh setup`'s closing lines say that the admin account runs the chat
  and is no one's, and name each person who still needs an account of
  their own (made there under Admin Panel > Users, then `sesh up`).
- `sesh user add --email` and `sesh user link` refuse the admin's email.
- `sesh doctor` has a new check, `webui-admin`. It fails when a person is
  linked to the admin's email, or when a person's own account has the
  admin role, and says how to fix each.

## Requirements

- FR-001 No person's account is Open WebUI's admin.
- FR-002 Nobody can be linked to the admin account.
- FR-003 `sesh doctor` fails while a person's account is an admin.

## Kept, and why

- sesh still doesn't make people's accounts: Open WebUI's sign-up stays
  off, and the person's password is theirs, not a sesh secret. Making the
  account (and handing over its first password) is a later change if it
  is wanted.
- `sesh init --admin-name` still names the admin account.
- An install whose admin is a person's account is not migrated (ADR 0043
  d30); the doctor's fix says how to move the admin to an account of its
  own.

## Not checked here

A real Open WebUI: the unit tests use a fake one. The stack tests already
make each person's account with the `user` role.
