# Implementation Plan: Operations

**Branch**: `claude/sharp-ramanujan-6b9nht` | **Date**: 2026-11-30 | **Spec**: [spec.md](spec.md)

## Summary

- **`sesh backup`** writes one operator-only `.tar.gz`, staged first, so a failure never leaves a partial archive. It holds:
  - `pg_dump` of each database, consistent while the stack runs;
  - each data volume, copied while its writers are paused for seconds;
  - sesh's files (secrets, key record, configuration, users, agents);
  - a manifest with versions and a checksum for every entry.

  (R1–R4)
- **`sesh restore <archive> [--replace]`** checks everything before touching anything. It then puts back the files and volumes, and restores each database into an empty one as the superuser. The existing migration then hands each service's objects to its own role (R5).
- **Schema versions:** a `schema_version` table and `sesh_core::SCHEMA_VERSION`.
  - `sesh up` backs up before any schema step and applies numbered steps.
  - It refuses a schema newer than the CLI, and a gateway image older than the schema.
  - The gateway refuses too, at start.

  (R6)
- **Version match:** `GET /admin/version`, and the doctor's `versions` check (R7).
- **The admin listener:** `/admin/*` moves to its own listener, port 7005, published on the host's loopback only. The approvals port answers "not found" for it. ADR 0024 (R8).
- **The phone check:** the doctor's `phone` check, plus `[ntfy] base_url` and `upstream_base_url` in `sesh.toml`, written into ntfy's config (R9).

## Technical Context

**Language/Version**: Rust 1.97 (`#![forbid(unsafe_code)]`), SQL.

**Primary Dependencies**: `tar` (new, MIT/Apache-2.0) and `flate2` (already in the lock), for the CLI's archive.

**Storage**:
- the archive files under `backups/`;
- a `schema_version` table in the gateway's database;
- numbered steps in `deploy/postgres/steps/`.

**Testing**:
- unit tests (archive, manifest, restore refusals, schema steps, the admin URL, the phone check, the ntfy config);
- a new `ops_stack` stack test with its CI job;
- `gateway_stack`, `isolation_stack` and `network_stack` updated for the admin port.

**Target Platform**: the home server's stack (Docker Compose).

**Project Type**: CLI and gateway changes.

**Performance Goals**: a small household's backup takes under 5 minutes, with services paused only while their own volume is copied.

**Constraints**:
- **No secret value printed** (constitution III).
- **The archive** is mode 0600 from creation.
- **Restore changes nothing** until the archive is verified and the target is known empty, or `--replace` has backed it up.

**Scale/Scope**:
- 3 new CLI commands or flags (`backup`, `restore`, `restore --replace`);
- 1 gateway listener;
- 1 table;
- 2 doctor checks;
- 1 `sesh.toml` table;
- 1 ADR;
- 1 stack test.

## Constitution Check

| Principle | Check |
|---|---|
| I. Only the control plane is trusted | The admin API leaves the tailnet-reachable port: tighter. |
| II. One way out | Unchanged. The backup's throwaway containers run with no network. |
| III. Agents never see secrets | The archive holds secrets, as `secrets.env` does: written 0600 and never printed. Nothing reaches an agent. |
| IV. Per-user isolation | Unchanged. Restore brings each user's data back where it was. |
| V. Side effects need approval | Unchanged. |
| VII. Each adopted component behind one module | Postgres stays behind the Compose seam (`exec_sql`, and the new `exec_to_file`). Docker volumes are reached through the same seam. |
| X. Every guarantee is executable | `ops_stack` restores a whole household and checks each part. Unit tests cover each refusal. |

**Gate**: passes. ADR 0024 records the admin listener (what talks to what) and the backup's scope. Post-design re-check: passes.

## Project Structure

### Documentation

```text
specs/017-operations/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── contracts/
│   ├── cli.md       # sesh backup, sesh restore, sesh.toml [ntfy], ports.admin
│   └── gateway.md   # the admin listener, /admin/version, the schema check
└── tasks.md
```

### Source code

```text
crates/sesh-core/src/lib.rs                     # SCHEMA_VERSION
crates/sesh-cli/src/backup.rs                   # new: backup, restore, manifest, staging
crates/sesh-cli/src/host/compose.rs             # exec_to_file, pause/unpause, volume copy in and out
crates/sesh-cli/src/up/mod.rs                   # schema check, backup before steps, the image's schema
crates/sesh-cli/src/config.rs                   # ports.admin, [ntfy]
crates/sesh-cli/src/ntfy.rs                     # base-url, upstream-base-url
crates/sesh-cli/src/credential.rs               # admin_url on ports.admin
crates/sesh-cli/src/doctor/                     # versions, phone
crates/sesh-cli/src/main.rs                     # backup, restore
crates/sesh-gateway/src/main.rs, pages/mod.rs   # the admin listener and router; --version; the schema check
deploy/postgres/gateway.sql, deploy/postgres/steps/
deploy/compose.yaml, deploy/eval/compose.yaml   # the admin port
crates/sesh-core/src/layout.rs                  # the admin port in the layout
crates/sesh-cli/tests/stack/ops.rs              # new: ops_stack
.github/workflows/ci.yml                        # ops_stack's job
docs/decisions/0024-admin-listener-and-backups.md
docs/architecture/solutions-architecture.md, AGENTS.md, README.md
```

**Structure Decision**: one new CLI module, `backup.rs`. The rest extends existing modules. No component is added. The admin API moves to its own port, which the architecture text records. The diagram shows no ports, so it's unchanged.

## Complexity Tracking

None.
