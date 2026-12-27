# 0064. Open WebUI's admin can't export the database or read others' chats

- **Status**: Superseded by 0117
- **Date**: 2026-12-13
- **Feature**: specs/066-webui-admin-export
- **Supersedes / Amends**: amends 0025 item 3 (two more pins)

## Context

The threat model (F15) found that Open WebUI's admin, the first person's
own account, could export everyone's chats from Settings > Database,
because `ENABLE_ADMIN_EXPORT` defaults on, and that admin chat access was
set off but never checked.

## Decision

Pin `ENABLE_ADMIN_EXPORT` and `ENABLE_ADMIN_CHAT_ACCESS` off in
`webui::PINS`, so Compose sets both and `sesh doctor` reads both back.

## Consequences

- Open WebUI's Settings > Database has no export of chats or users;
  sesh's own backup is the way to copy its database.
- The admin is still a person's account; a dedicated admin is left for
  a decision.
