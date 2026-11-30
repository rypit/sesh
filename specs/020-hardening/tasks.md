---
description: "Task list for feature 020: hardening"
---

# Tasks: Hardening: reply limits, feeds' home network, the audit log, login floods and two principle checks

**Input**: `specs/020-hardening/` (spec, plan, research, data-model, contracts, quickstart)

**Tests**: required (constitution X). Each unit test is written failing first, and each stack step before the code it checks.

## Phase 1: Setup

- [x] T001 Write ADR `docs/decisions/0026-hardening.md`, covering:
  - reply limits (R1);
  - the feed check and its residual risks (R2);
  - the audit reader as the operator and retention through one function, keeping the gateway write-only (R3, R4);
  - alerts (R5);
  - the login limiter (R6);
  - the principle checks (R7, R8);
  - the options considered.

## Phase 2: Foundational

- [x] T002 Unit tests first, then in `sesh_core::GatewaySettings`:
  - `reply_limits`, `feed_allow`, `login_failures_per_minute` and `audit` (data-model.md), with defaults;
  - validation refuses `retention_days < 30` and zero limits.
- [x] T003 `[gateway.audit]` in `sesh.toml`: `[gateway]` is already the gateway's settings, validated on load (`config.rs` calls `GatewaySettings::validate`), so T002's validation covers it.

## Phase 3: User Story 1 — reply limits (P1) 🎯 MVP

- [x] T004 [US1] Unit tests first (a local axum server returning: a body over the limit with and without `Content-Length`; a body exactly at the limit; a slow chunked body), then `crates/sesh-gateway/src/limits.rs`: `read`, `json` and `text`.
- [x] T005 [US1] Move every reply read to `limits.rs`:
  - `connectors/mod.rs`;
  - `connectors/feeds.rs`;
  - `connectors/docs.rs` (the original download at `upload_max_bytes`);
  - `google.rs`;
  - `secrets.rs`;
  - `embed.rs`;
  - `browser/cdp.rs`.

  Over-limit errors are refused and audited `reply too large`. Unit test: a connector call over its limit is refused and audited.
- [x] T006 [US1] Source test `every_reply_is_read_under_a_limit` in the gateway: no `.json().await`, `.text().await`, `.bytes().await` or `bytes_stream(` on a reply outside `limits.rs`, except `relay.rs` (named with its reason).
- [x] T007 [US1] The stub serves a 3 MB search reply for the query `huge reply`. Stack step in `hardening_stack`: the call is refused naming the limit, audited, and the next call works.

## Phase 4: User Story 2 — feeds and the home network (P1)

- [x] T008 [US2] Move `public()` and its tests from `browser/egress.rs` to `crates/sesh-gateway/src/netaddr.rs`. The browser uses it from there.
- [x] T009 [US2] Unit tests first, then the feed check in `connectors/feeds.rs`:
  - resolve the host;
  - refuse when nothing resolves or any address isn't public and the host isn't in `feed_allow`;
  - audit the refusal, without calling Miniflux.

  Cases: literal v4, v6 and mapped addresses; `localhost`; a public literal; an allowed host.
- [x] T010 [US2] `feed_allow = ["stub-llm"]` in `relax()`, listed in `TEST_RELAXATIONS`, where the existing relaxation test covers it. Stack step in `production_stack`: the gateway refuses the fake feed with "home network" before Miniflux.

## Phase 5: User Story 3 — the audit log (P2)

- [x] T011 [US3] `deploy/postgres/gateway.sql`:
  - `audit_prune()`, `SECURITY DEFINER`, refusing under 30 days, in batches of 10,000;
  - `EXECUTE` for `sesh_gateway` only;
  - the `audit_at` index;
  - `SCHEMA_VERSION = 3` (2 is 018's), with step 3 (`deploy/postgres/steps/3.sql`) in `up::STEPS`.

  Update the CLI's migration grants test.
- [x] T012 [US3] Unit tests first, then the gateway's retention task: an `Audit::prune(days)` loop over the function, and one row when rows went.
- [x] T013 [US3] Unit tests first (the filter checks, the SQL built from validated values, owner expansion, the time forms, the output), then `crates/sesh-cli/src/audit.rs`: `sesh audit` and `sesh audit prune` (contracts/cli.md).
- [x] T014 [US3] Unit tests first, then `crates/sesh-gateway/src/alerts.rs`: per-agent windows, one push per window, bounded. `Audit`'s tap sends a refused agent's name. The gateway's task pushes to `audit.operator_topic`.
- [x] T015 [US3] The operator's channel:
  - the `NTFY_OPERATOR_PASSWORD` secret row;
  - `ntfy.rs` gives the gateway write access to `sesh_operator`, and a reader `sesh_operator` reading only it;
  - `sesh up` prints how to subscribe, once.

  Unit tests for the config and the secret row.
- [x] T016 [US3] The doctor's `audit-refusals` reads `[gateway.audit]`.
- [x] T017 [US3] Stack steps in `hardening_stack`:
  - `sesh audit` with each filter;
  - refusals to the threshold, giving one push on `sesh_operator`, and none for more refusals in the window;
  - `sesh audit prune` after back-dating rows as the superuser;
  - rotating `NTFY_OPERATOR_PASSWORD`;
  - a secret scan of the outputs.

## Phase 6: User Story 4 — login floods (P2)

- [x] T018 [US4] Unit tests first, then the `LoginLimiter` in `auth.rs`:
  - per source (IPv6 by /64);
  - 429 over the limit;
  - a valid token always served;
  - the first failure audited at once, then at most one aggregate row per window;
  - bounded, with eviction flushing.

  Serve the agent listener with connect info.
- [x] T019 [US4] Stack step in `hardening_stack`: 200 bad tokens, then 429s and at most 2 rows; the agent's own calls are served throughout.

## Phase 7: User Story 5 — principle checks (P3)

- [x] T020 [US5] `crates/sesh-cli/tests/principles.rs`:
  - VIII: the component map and the marker scan (R8);
  - VI: agent-plane mounts read-only and no shared volumes with the trusted plane (R7.1), and configuration types deserialized only in their loaders, with `policy_rules` written only by the policy store's callers (R7.2).

  Each check first fails on a planted violation in a temporary copy of the sources.
- [x] T021 [US5] Stack step in `ops_stack` (R7.3):
  - plant instruction-shaped memory and a document;
  - run `sesh up`;
  - `gateway.toml`, the rules and the agent's connectors are unchanged.
- [x] T022 [US5] FR-024: the checks are named in ADR 0026 and `AGENTS.md` (T024). The constitution is unchanged: no principle changes, and principle X asks for an amendment only when a check is weakened or removed.

## Phase 8: Polish

- [x] T023 The new stack test's CI matrix entry; the stack tests' `SOURCES` list.
- [x] T024 Docs:
  - `docs/architecture/solutions-architecture.md`: reply limits, the feed check, the audit reader, retention, alerts, the login limit;
  - `AGENTS.md`: `sesh audit`, and the new rules (reply reads through `limits.rs`, the component map);
  - `README.md`: the roadmap.
- [x] T025 `make check`, then open the PR. CI runs the stack tests.
