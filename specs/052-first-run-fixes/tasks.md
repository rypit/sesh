---
description: "Task list for spec 052: first-run fixes in the chat"
---

# Tasks: First-run fixes in the chat

**Tests**: test-first (the constitution). Run one `cargo test` process at a time.

## US1: `agent-main` is not offered

- [x] T001 [US1] `webui.rs` tests, failing: the sync writes `agent-main` hidden and each agent not; `plain_entry_meta` has built-in tools off and is hidden (FR-001, FR-002).
- [x] T002 [US1] `doctor/webui.rs` test, failing: an un-hidden `agent-main` fails by name (FR-003).
- [x] T003 [US1] `webui.rs`: `plain_entry_meta`, `is_hidden`, `write_model_entry`, the fingerprint; `doctor/webui.rs`: the check. T001 and T002 pass.
- [x] T004 [US1] `household_stack`: each person's picker is their agent alone; the admin's has no `agent-main` (SC-001).

## US2: the admin account has a person's name

- [x] T005 [US2] `init.rs` and `setup.rs` tests, failing: `--admin-name` written and kept; bad names refused with nothing written; the email's local part by default; setup asks on a new install, offers `$USER`, re-asks a bad name, and says the name in its plan (FR-004 to FR-006).
- [x] T006 [US2] `init.rs`, `setup.rs`, `main.rs`, `secrets.rs` (row), `deploy/compose.yaml`. T005 passes.
- [x] T007 [US2] `household_stack`: the admin's Open WebUI name is `WEBUI_ADMIN_NAME` (SC-002).

## Close

- [x] T008 `docs/architecture/solutions-architecture.md`: the model list and the admin's name.
- [ ] T009 `make check`.
- [ ] T010 CI: `household_stack`. Not run in the session this was written in (no Docker there).
