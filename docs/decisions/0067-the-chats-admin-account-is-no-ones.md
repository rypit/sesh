# 0067. The chat's admin account is no one's

- **Status**: Superseded by 0117
- **Date**: 2026-12-13
- **Feature**: specs/069-webui-admin
- **Supersedes / Amends**: amends specs/052 FR-004 and specs/048 plan D5

## Context

The threat model (F15) found that a new install's Open WebUI admin was
its first person's own account. Open WebUI's admin can read every
account's chats and settings, so that person could read everyone else's,
against ADR 0022 d1.

## Decision

1. The admin account is sesh's, linked to no person: `sesh setup` keeps
   `sesh init`'s admin email, and `sesh user add`/`link` refuse it.
2. Each person chats from an account of their own with the `user` role.
3. `sesh doctor` (`webui-admin`) fails while a person is linked to the
   admin's email or has an admin account.

## Consequences

- A new install has one more step: as the admin, add the first person's
  account in Open WebUI, then `sesh up`. The closing lines say so.
- The admin's password (WEBUI_ADMIN_PASSWORD in secrets.env) is for
  running the chat; nobody chats from it.
