# Spec: Open WebUI's admin can't export the database or read others' chats

- **Feature**: 066-webui-admin-export
- **Date**: 2026-12-13
- **Threat model**: finding F15 (the part that needs no decision)
- **Decision**: ADR 0064 (amends ADR 0025 item 3)

## Why

Open WebUI's admin is the first person's own account. `ENABLE_ADMIN_EXPORT`
wasn't set, so it stayed on (v0.14.0's default), and that account could
export every person's chats (`/api/v1/chats/all/db`) from Settings >
Database; the raw database download is SQLite-only and sesh uses
Postgres. `ENABLE_ADMIN_CHAT_ACCESS` was set off in
`compose.yaml` but not in `webui::PINS`, so `sesh doctor` never checked it.

## What changes

Both are pinned `"False"` in `webui::PINS` and `deploy/compose.yaml`, and
listed in `webui/switches.txt`; `sesh doctor`'s `webui-features` reads
each back (`features.enable_admin_export`,
`features.enable_admin_chat_access`).

## Requirements

- FR-001 No Open WebUI account can export every person's chats.
- FR-002 No Open WebUI account can read another person's chats.
- FR-003 `sesh doctor` fails if either is on.

## Left for a decision

- A dedicated Open WebUI admin linked to no person, and a doctor check
  that no person is admin (ADR 0022 d1).
