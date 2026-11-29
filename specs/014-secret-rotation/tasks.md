---
description: "Task list for feature 014: durable secret-store setup and secret rotation"
---

# Tasks: Durable secret-store setup and secret rotation

**Input**: `specs/014-secret-rotation/` (spec, plan, research, data-model, contracts, quickstart)

**Tests**: required (constitution X). Each unit test is written failing first, and each stack step before the code it checks.

## Phase 1: Setup

- [ ] T001 ADR `docs/decisions/0021-secret-rotation.md`: the four classes, the up guard, the salt key's split from the router's master key, rotation's order (apply → save → restart → check → revoke), and why setup-only values aren't rotated (research R1–R6).

## Phase 2: Foundational

- [ ] T002 Unit tests first, then the `SECRETS` table in `crates/sesh-cli/src/secrets.rs`, per data-model.md:
  - **Fields:** `Secret.name` (with patterns for agent and user keys), `Secret.class`, `Secret.readers`, `Secret.apply`, `Secret.generated`, `Secret.purpose` and `Secret.where_to_change`, filled from research R1's table.
  - **`GENERATED`** is derived from it.
  - **Tests:**
    - every `${VAR}` in `deploy/compose.yaml` that names a `secrets.env` key has a row;
    - every reader is a Compose service;
    - every key `init`, `up`, `user add`, `agent add` and `infisical::ensure` can write has a row (FR-006, FR-017).
- [ ] T003 [P] Unit tests first, then secrets backups and the rotation record in `crates/sesh-cli/src/secrets.rs`:
  - `backup(dir)` writes the file at data-model.md's `Secrets backup` path, with its modes, and keeps the newest ten;
  - `newest_backup_with(dir, key)` finds the newest backup that holds a key;
  - the rotated-times file follows data-model.md's `Rotation record`;
  - the lock follows data-model.md's `Rotation lock`, including a stale lock being taken over.
- [ ] T004 Unit tests first, then `LITELLM_SALT_KEY` (research R3):
  - in `SECRETS`, as keep;
  - in `deploy/compose.yaml`, on LiteLLM;
  - `up` sets it to the current `LITELLM_MASTER_KEY` when it's missing on a stack that has data, and generates it on a new install (`crates/sesh-cli/src/up/mod.rs`).

## Phase 3: US1, setup survives a failure at any step (P1) 🎯 MVP

**Goal**: Every setup value is saved as it arrives, every step finds what it would create, and a lost token stops with the recovery path.

**Independent test**: With fake Infisical failing at each step in turn, a rerun ends with one project, one identity and a saved login.

- [ ] T005 [US1] Unit tests first, then `crates/sesh-cli/src/infisical.rs` `ensure`, per research R4 and data-model.md's `Setup progress`:
  - a save callback runs after each value;
  - before creating, it looks up the project, the identity, universal auth and the membership;
  - `INFISICAL_GATEWAY_IDENTITY_ID` and `INFISICAL_GATEWAY_CLIENT_SECRET_ID` are saved;
  - "already a member" counts as done.

  Tests: a failure at each of the six steps, then a rerun, gives no duplicate creation calls (`FakeHttp` records them). A complete setup makes no calls (FR-001 to FR-003, SC-001).
- [ ] T006 [US1] Unit tests first, then the lost-token and already-bootstrapped refusals, with contracts/cli.md's wording. Callers: `infisical.rs`, and `crates/sesh-cli/src/up/mod.rs`, which saves after each step (FR-004).
- [ ] T007 [P] [US1] Unit tests first, then the gateway's `GET /admin/secret-store` (contracts/gateway-admin.md):
  - a forced fresh login in `crates/sesh-gateway/src/secrets.rs`;
  - the route in `crates/sesh-gateway/src/pages/mod.rs`.

  Tests use a fake Infisical that accepts, then refuses, the login.
- [ ] T008 [US1] Unit tests first, then `sesh doctor`'s `secret-store` check in `crates/sesh-cli/src/doctor/mod.rs`, with the reason on failure (FR-005, SC-006).

## Phase 4: US2, data-encrypting keys are never silently replaced (P1)

**Goal**: `sesh up` generates no missing key on a stack with data; keep keys are never rotated.

**Independent test**: Remove `INFISICAL_ENCRYPTION_KEY` on a stack holding a credential; `sesh up` stops with nothing changed.

- [ ] T009 [US2] Unit tests first, then the up guard in `crates/sesh-cli/src/up/mod.rs`:
  - it uses data-model.md's `Stack has data` rule (with `FakeCompose` answering the volume lookup);
  - it stops before any Compose call, with contracts/cli.md's message, naming the newest backup for each key.

  Tests:
  - a new install still generates everything;
  - a stack with data and a missing keep key stops;
  - a missing rotate key stops and names `sesh secret rotate`;
  - no Compose call happens in either case (FR-007, SC-002).
- [ ] T010 [US2] Unit test first: `sesh secret rotate` refuses keep and setup-only keys with contracts/cli.md's wording, and changes nothing (FR-008). In `crates/sesh-cli/src/secret_cmd.rs`.

## Phase 5: US3, rotate one secret end to end (P2)

**Goal**: `sesh secret list` and `sesh secret rotate` for every rotatable secret.

**Independent test**: `rotation_stack` rotates each rotatable secret, and every service still works.

- [ ] T011 [US3] Unit tests first, then `sesh secret list [--json]` in `crates/sesh-cli/src/secret_cmd.rs`, with the subcommand in `crates/sesh-cli/src/main.rs` (contracts/cli.md, FR-014). One test checks no value appears in the output.
- [ ] T012 [US3] Unit tests first, then the rotation steps in `crates/sesh-cli/src/secret_cmd.rs`, per research R6:
  - the lock, the backup, a hash check, apply, an atomic save, recreating the readers, the checks and the record;
  - `--yes` for signs-out secrets;
  - `--resume`;
  - the partial-failure report.

  Tests use `FakeCompose` to fail at each step and check what was saved and what was reported (FR-009 to FR-011, FR-013, FR-015).
- [ ] T013 [US3] Unit tests first, then each `Secret.apply` (data-model.md) in `crates/sesh-cli/src/secret_cmd.rs`:
  - environment only;
  - Postgres roles through the migration, and the superuser through `ALTER ROLE` on stdin;
  - a Redis and its client;
  - the ntfy config;
  - router keys: create, rewrite the consumer, delete the old one;
  - runtime files;
  - Open WebUI's admin password through its API.

  No value may appear on a command line: the tests check every `FakeCompose` argument list.
- [ ] T014 [P] [US3] Unit tests first, then `POST /admin/paperless/admin-password` and `POST /admin/feeds/admin-password` (contracts/gateway-admin.md):
  - in `crates/sesh-gateway/src/connectors/docs.rs` and `feeds.rs`;
  - routes in `crates/sesh-gateway/src/pages/mod.rs`;
  - tested against the fake Paperless and Miniflux.

  Then their `ServiceAdmin` apply in `crates/sesh-cli/src/secret_cmd.rs` (research R5).
- [ ] T015 [US3] Unit tests first, then rotating `INFISICAL_GATEWAY_CLIENT_SECRET` in `crates/sesh-cli/src/infisical.rs`. The order is: issue, save, recreate the gateway, check `/admin/secret-store`, revoke the old secret by its id. A failed check doesn't revoke (FR-012).
- [ ] T016 [US3] Stack test, written first: `rotation_stack` in a new `crates/sesh-cli/tests/stack/rotation.rs`, per research R9 and quickstart.md §4.
  - Rotate every rotate and signs-out secret, with `--yes`. After each, check:
    - chat;
    - an agent call;
    - the approval channel;
    - a stored credential;
    - a document search and a feed list;
    - `sesh doctor`.
  - Then the up guard with `INFISICAL_ENCRYPTION_KEY` removed, and the credential read back after restoring it.
  - Check that no value appears in any output or container log (SC-003 to SC-005).
  - Add a CI matrix entry in `.github/workflows/ci.yml`, and the module to `crates/sesh-cli/tests/stack/main.rs`'s sources.

## Phase 6: Polish

- [ ] T017 [P] Docs:
  - `docs/architecture/solutions-architecture.md` (operations: rotation, backups and the up guard);
  - `AGENTS.md` (`sesh secret list|rotate`, and a new secret needs a `SECRETS` row);
  - `README.md` (014 on the roadmap);
  - `specs/004-secrets-approvals` cross-reference where it says "delete the line and run `sesh up`".
- [ ] T018 Run `make check`, then locally, one at a time: `rotation_stack`, `secrets_stack`, `google_docs_stack` and `foundation_stack`. Record the results in the PR.

## Dependencies

- **Setup and foundation:** T001 first. T002 comes before everything else, T003 before T009 and T012, and T004 before T013.
- **US1:** T005, then T006. T007 can run in parallel, then T008.
- **US2:** T009 needs T002 and T003. T010 needs T002.
- **US3:** T011 needs T002. T012 needs T003. T013 needs T012. T014 can run in parallel, then joins T013. T015 needs T005 and T007. T016 needs everything before it.
- **Polish** comes last.

## Parallel examples

- T003 alongside T002's tests.
- T007 (gateway) alongside T005 and T006 (CLI).
- T014's gateway half alongside T012.

## Implementation strategy

- **The MVP is US1 plus US2:** durable setup and the up guard stop the two ways data is lost today. They can ship before rotation if needed.
- **US3 adds rotation.** `rotation_stack` is the final check.
- **One PR for the feature.** The stack tests run locally, one at a time, before CI.
