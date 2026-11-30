---
description: "Task list for feature 017: operations"
---

# Tasks: Operations: backup, restore, upgrades, the admin port and the phone check

**Input**: `specs/017-operations/` (spec, plan, research, data-model, contracts, quickstart)

**Tests**: required (constitution X). Each unit test is written failing first, and each stack step before the code it checks.

## Phase 1: Setup

- [x] T001 Write ADR `docs/decisions/0024-admin-listener-and-backups.md`, covering:
  - the admin listener (research R8);
  - the backup's scope and what's left out (R1);
  - restore by superuser, then hand-over (R5);
  - schema versions (R6);
  - options considered.
- [x] T002 Add the `tar` dependency to the workspace and `crates/sesh-cli/Cargo.toml` (and `flate2`, already in the lock). Then `cargo deny check` passes.

## Phase 2: Foundational

- [x] T003 Unit tests first, then `sesh_core::SCHEMA_VERSION = 1`, and the `schema_version` table in `deploy/postgres/gateway.sql`:
  - owned by the superuser;
  - SELECT granted to `sesh_gateway`.

  Then the CLI's migration grants test.
- [x] T004 Unit tests first (`FakeCompose`), then extend the Compose seam in `crates/sesh-cli/src/host/compose.rs` with:
  - `exec_to_file`: a command's stdout streamed to a file, binary-safe;
  - `exec_from_file`: a file streamed to a command's stdin;
  - `pause` and `unpause`;
  - `volume_to_file` and `volume_from_file` (`docker run --rm --network none -v … <postgres image> tar`);
  - `project_volumes`.

## Phase 3: US3, the admin API off the phone's port (P1)

This comes first: backup and the doctor use the admin API.

- [x] T005 [US3] Unit tests first, then in the gateway:
  - split `pages::router` into an approvals router and an admin router, with every `/admin` route on the admin one;
  - a `SESH_ADMIN_LISTEN` listener, binding as the approvals listener does (`crates/sesh-gateway/src/main.rs`);
  - `GET /admin/version`;
  - `sesh-gateway --version`.

  Test: every `/admin` path on the approvals router answers 404.
- [x] T006 [US3] Unit tests first, then in the CLI:
  - `ports.admin` (default 7005) in `crates/sesh-cli/src/config.rs`;
  - `admin_url()` on it (`credential.rs`), with `SESH_ADMIN_PORT` overriding;
  - Compose publishing `127.0.0.1:${SESH_ADMIN_PORT:-7005}:7005` (`deploy/compose.yaml`) and the gateway's `SESH_ADMIN_LISTEN`;
  - the eval gateway's admin port (`deploy/eval/compose.yaml`, `crates/sesh-cli/src/eval/`);
  - the layout (`crates/sesh-core/src/layout.rs`).
- [x] T007 [US3] Stack steps, written first:
  - `isolation_stack`: `/admin` on 7002 is 404 with the admin token, and an agent token on 7005 is refused;
  - `network_stack`: the admin port is reachable from no other container;
  - `gateway_stack`: `sesh policy` and `sesh credential` work through 7005.

## Phase 4: US1, backup and restore (P1) 🎯 MVP

- [x] T008 [US1] Unit tests first, then `crates/sesh-cli/src/backup.rs`, the archive:
  - staging;
  - the manifest and checksums (data-model.md);
  - packing (`tar` + `flate2`);
  - mode 0600 from creation;
  - the free-space check;
  - no partial archive on failure;
  - files with their modes;
  - keeping the newest 5 pre-upgrade archives.
- [x] T009 [US1] Unit tests first, then `sesh backup` in `backup.rs` and `main.rs`:
  - start Postgres if it's down, and stop it again afterwards, so a stopped stack is left stopped (US1 scenario 5);
  - `pg_dump -Fc` each database (R2);
  - pause, copy and unpause each volume's writers (R3);
  - take the rotation lock;
  - print the report (contracts/cli.md).

  Tests: the call order against `FakeCompose`, and no secret value in the output.
- [x] T010 [US1] Unit tests first, then `sesh restore <archive> [--replace]` (R5):
  - verify every checksum and the versions;
  - refuse existing data, or with `--replace` back up first and then remove the stack and its volumes;
  - take the rotation lock, as backup does;
  - put back the files with their modes;
  - fill the volumes;
  - start Postgres and migrate;
  - drop, create and `pg_restore` each database as the superuser;
  - migrate again;
  - stop.

  Tests: each refusal changes nothing; the order of the steps.
- [x] T011 [US1] Stack test `ops_stack` (`crates/sesh-cli/tests/stack/ops.rs`), written first, and its CI job in `.github/workflows/ci.yml`:
  1. build the household of research R10;
  2. `sesh backup`;
  3. remove everything;
  4. `sesh restore`, then `sesh up`;
  5. check every item, and that `testcred` still works;
  6. scan the logs and outputs for secret values.

## Phase 5: US2, upgrades that check themselves (P1)

- [x] T012 [US2] Unit tests first, then in `crates/sesh-cli/src/up/mod.rs` (R6):
  - read the recorded version;
  - back up before a step, or before the first recording on a stack with data;
  - apply `deploy/postgres/steps/<n>.sql` in order, each in a transaction with its row;
  - refuse a newer schema;
  - before starting the gateway, run `sesh-gateway --version` from the image, and refuse an older one.
- [x] T013 [US2] Unit tests first, then the gateway's schema check at start (contracts/gateway.md).
- [x] T014 [US2] Unit tests first, then the doctor's `versions` check (R7).
- [x] T015 [US2] Stack steps in `ops_stack`, written first:
  - the first `sesh up` records schema 1;
  - with the recorded version raised by hand, `sesh up` refuses and names both versions, and the gateway refuses at start;
  - put the row back.

## Phase 6: US4, the doctor checks the phone path (P2)

- [x] T016 [US4] Unit tests first, then `[ntfy] base_url` and `upstream_base_url` in `config.rs`, written into ntfy's server config (`crates/sesh-cli/src/ntfy.rs`).
- [x] T017 [US4] Unit tests first, then the doctor's `phone` check (R9), with the Tailscale seam asked about 7002 and 8090.
- [x] T018 [US4] Stack step in `ops_stack`: the default install's doctor warns about the loopback link base, naming the fix.

## Phase 7: Polish

- [x] T019 Docs:
  - `docs/architecture/solutions-architecture.md`: the admin listener, backup and restore, schema versions, the phone check;
  - `AGENTS.md`: `sesh backup` and `sesh restore`, the admin port, schema steps;
  - `README.md`: Operator mode and the roadmap.
- [ ] T020 Tick the items 012–016 fixed in issue #17, naming the feature for each (with the user's go-ahead), and link 017's PR.
- [ ] T021 `make check`, then open the PR. CI runs the stack tests.

## Dependencies

- T001 and T002 first, then T003 and T004.
- **US3** (T005–T007) next.
- **US1** (T008–T011) follows T004 and T006.
- **US2** (T012–T015) follows T003 and T009, since an upgrade backs up first.
- **US4** (T016–T018) is independent after T006.
- Polish comes last.
