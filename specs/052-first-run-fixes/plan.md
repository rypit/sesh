# Implementation Plan: First-run fixes in the chat

**Branch**: `claude/project-thread-rfdyfp` | **Date**: 2026-12-13 | **Spec**: [spec.md](spec.md) | **ADR**: none (no principle, boundary, scope or threat changes)

## Summary

- **US1** (`crates/sesh-cli/src/webui.rs`): `plain_entry_meta()` is
  `entry_meta()` with `hidden: true`; `sync` writes `agent-main` with it
  (`write_model_entry`), still for everyone; the sync fingerprint
  includes it, so an install re-syncs. `doctor/webui.rs` checks it.
- **US2** (`init.rs`, `setup.rs`, `main.rs`, `secrets.rs`,
  `deploy/compose.yaml`): `WEBUI_ADMIN_NAME`, its row, `--admin-name`,
  `valid_admin_name` and `default_admin_name`; setup's question.

## Verified (Open WebUI v0.13.5)

- `src/lib/utils/index.ts` `resolveDefaultModelIds` and `Chat.svelte`
  filter out `info.meta.hidden` models from the picker and the default.
- `backend/open_webui/utils/task.py` `get_task_model_id` takes the task
  model from all models, hidden or not.
- `backend/open_webui/env.py`: `WEBUI_ADMIN_NAME` defaults to `Admin`;
  `main.py` uses it only when it makes the admin account.

## Testing

Unit: `webui` (sync, the plain entry), `doctor::webui`, `init`, `setup`.
Stack: `household_stack` (each picker; the admin's name), in CI.
