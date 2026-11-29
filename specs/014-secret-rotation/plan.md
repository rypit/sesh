# Implementation Plan: Durable secret-store setup and secret rotation

**Branch**: `claude/sharp-ramanujan-6b9nht` | **Date**: 2026-11-29 | **Spec**: [spec.md](spec.md)

## Summary

- **Durable setup:**
  - `infisical::ensure` saves each value Infisical returns before its next call, and looks for each thing before creating it (R4).
  - A lost admin token, or a bootstrap Infisical says is already done, stops `sesh up` with the two recovery paths:
    - restore the newest secrets backup;
    - `sesh secret reset-store --yes`, which says it deletes every stored credential.
  - `sesh doctor` gains `secret-store`, through a new gateway admin route that forces a fresh login (R7).
- **The up guard:** on a stack that has data, `sesh up` generates no missing key. It stops, naming each missing key, its backup, and `sesh secret rotate` where that can rebuild it (R2).
- **One table of secrets, `SECRETS`:** each name's class, its readers, how it's applied and its purpose (R1, R8).
  - `GENERATED` is derived from it.
  - Tests tie it to the Compose files and to every key sesh writes.
- **The router's salt key:** `LITELLM_SALT_KEY` (class keep) splits encryption from the router's master key. Existing installs set it to the current master key (R3).
- **Rotation:**
  - `sesh secret rotate <NAME> [--yes] [--resume]` runs: lock, backup, apply, save, recreate the readers, check them, record the time (R6).
  - `sesh secret list` shows each secret's name, readers, class and last rotation.
  - Paperless's and Miniflux's admin passwords change through two new gateway admin routes, so each service is still reached through one module (R5).
  - The gateway's Infisical login is replaced before the old one is revoked.
- **ADR 0021:** secret classes, the up guard, and rotation.

## Technical Context

**Language/Version**: Rust 1.100 (`#![forbid(unsafe_code)]`), SQL, YAML.

**Primary Dependencies**: none new.

**Storage**:
- **`secrets.env`:** gains `LITELLM_SALT_KEY`, `INFISICAL_GATEWAY_IDENTITY_ID` and `INFISICAL_GATEWAY_CLIENT_SECRET_ID`.
- **New files:** `backups/secrets/secrets.env.<stamp>`, `secrets-meta.toml` and `.rotate.lock`.
- **No database schema changes.**

**Testing**:
- **Unit tests:**
  - each setup failure point and its rerun;
  - the up guard;
  - each rotation class, and failure at each step;
  - the backups and the lock;
  - the table's completeness against the Compose files and the keys sesh writes;
  - the gateway's three new admin routes, with fakes.
- **Stack tests (each feature's own; research R9):** every rotatable secret is rotated by the stack test that checks its service; a guard test keeps that complete. `secrets_stack` also removes the encryption key and checks that `sesh up` stops.

**Target Platform**: the household server; CI with no container internet.

**Project Type**: CLI and gateway changes.

**Performance Goals**: one rotation takes under 2 minutes (SC-004).

**Constraints**:
- **No value is ever on a command line,** in output or in a log (FR-016). Values go to containers by environment, stdin or a request body on the loopback admin port.
- **Each adopted service is reached through its one module.**

**Scale/Scope**: about 30 named secrets, plus per-agent and per-user ones; 3 gateway admin routes; 3 new CLI commands (`list`, `rotate`, `reset-store`).

## Constitution Check

| Principle | Check |
|---|---|
| I. Only the control plane is trusted | All the work is in the CLI and the gateway. The gateway's new routes are on its admin listener, behind the admin token. |
| II. One way out | Unchanged. |
| III. Agents never see secrets | Strengthened: no value is printed or logged; backups are private; nothing reaches an agent. Rotation lets a leaked value be replaced. |
| IV. Per-user isolation | Unchanged. A user's ntfy password rotates on its own. |
| V. Side effects need approval | Not applicable: these are operator commands, not agent actions. |
| VI. Agent content never becomes instructions | Unchanged. |
| VIII. Adopt before build | Infisical stays; rotation uses each service's own password-change API. |
| X. Every guarantee is executable | Every rule has a test: the table's completeness, the up guard, setup resumption, each rotation, and each stack test's rotations, kept complete by a guard test. |

Post-design re-check: still passes. The new gateway routes reach Paperless and Miniflux only through their connector modules.

## Project Structure

### Documentation

```text
specs/014-secret-rotation/
├── plan.md, research.md, data-model.md, quickstart.md
├── contracts/
│   ├── cli.md             # sesh secret list | rotate | reset-store; the up guard's messages
│   └── gateway-admin.md   # /admin/secret-store, /admin/paperless/admin-password, /admin/feeds/admin-password
└── tasks.md
```

### Source code

```text
crates/sesh-cli/src/secrets.rs           # SECRETS table, classes, backups, rotated-times, the lock
crates/sesh-cli/src/secret_cmd.rs        # new: sesh secret list | rotate | reset-store
crates/sesh-cli/src/webui.rs             # new: the CLI's one route to Open WebUI's API (admin password)
crates/sesh-cli/src/infisical.rs         # durable, idempotent ensure; rotate the gateway's client secret
crates/sesh-cli/src/up/mod.rs            # the up guard; LITELLM_SALT_KEY for existing installs
crates/sesh-cli/src/doctor/mod.rs        # secret-store check
crates/sesh-cli/src/main.rs              # the secret subcommand
crates/sesh-gateway/src/pages/mod.rs     # the three admin routes
crates/sesh-gateway/src/connectors/{docs,feeds}.rs   # set the admin password
crates/sesh-gateway/src/secrets.rs       # a forced fresh login for the check
deploy/compose.yaml                      # LITELLM_SALT_KEY
crates/sesh-cli/tests/stack/rotation.rs, .github/workflows/ci.yml
docs/decisions/0021-secret-rotation.md, docs/architecture/solutions-architecture.md, README.md, AGENTS.md
```

**Structure Decision**: The new CLI modules are `secret_cmd.rs`, and `webui.rs`, the CLI's one route to Open WebUI. Everything else extends existing modules.

## Complexity Tracking

None.
