# Implementation Plan: Hardening

**Branch**: `claude/sharp-ramanujan-6b9nht` | **Date**: 2026-11-30 | **Spec**: [spec.md](spec.md)

## Summary

The review's remaining open items (#17), in five parts:

- **Reply limits** (R1): one gateway module, `limits.rs`, reads every connector's outside reply under a size limit. A reply over the limit is refused and audited, never cut. A source test keeps every reply read going through it.
- **Feeds and the home network** (R2): the gateway resolves a new feed's host and refuses any non-public address before Miniflux is called. The address rule is the one the browser proxy uses, moved to `netaddr.rs`. Stub mode's allowance for its fake feeds is a listed testing relaxation (`feed_allow`).
- **The audit log** (R3–R5):
  - `sesh audit` reads it as the operator, with filters.
  - A narrow database function deletes rows past the retention age, which the gateway calls daily, keeping its write-only hold on the log.
  - The gateway counts refusals as it writes them, and pushes once per agent per window to a new operator topic.
- **Login floods** (R6): failed agent logins are limited per source, and audited at most twice per source per minute.
- **Principle checks** (R7, R8): agent-writable mounts are read-only and agent-written content never feeds configuration (static, source and stack checks); a component map keeps each adopted component's API in one module.

## Technical Context

**Language/Version**: Rust 1.97 (`#![forbid(unsafe_code)]`), SQL.

**Primary Dependencies**: none new. reqwest's `Response::chunk()`, tokio's `lookup_host` and axum's `ConnectInfo` are already available.

**Storage**:
- `audit_prune()` and an `audit (at)` index in `deploy/postgres/gateway.sql`;
- schema version 3 (2 is 018's);
- a new secret, `NTFY_OPERATOR_PASSWORD`.

**Testing**:
- unit tests for each part;
- `principles.rs`, a source and Compose test in `make check`;
- stack steps in a new `hardening_stack` (reply limit, login flood, audit reader, alert, retention, operator password rotation), `production_stack` (the gateway refuses a private feed) and `ops_stack` (planted instructions change nothing).

**Target Platform**: the home server's stack.

**Project Type**: gateway and CLI changes.

**Performance Goals**: `sesh audit` answers in under 5 s on a million rows, using the new `at` index; retention deletes in batches of 10,000.

**Constraints**:
- **The gateway keeps INSERT-only access to `audit`** (it gains EXECUTE on one function that can't touch rows under 30 days old).
- **No secret value in any output, row or push** (constitution III).
- **Out of scope**: the relay (#64), approvals and elicitation (#60).

**Scale/Scope**:
- 1 CLI command (`sesh audit`, with `prune`);
- 3 gateway modules (`limits.rs`, `netaddr.rs`, `alerts.rs`);
- 1 SQL function;
- 1 secret;
- 1 testing relaxation;
- 2 settings tables (`[gateway.audit]` in `sesh.toml`, and the gateway's `reply_limits` and `audit` blocks);
- 1 ADR (0026);
- 1 new stack test.

## Constitution Check

- **I. Control plane:** all new code is in the gateway and the CLI (Rust). ✅
- **II. One way out:** the feed check narrows what an agent can reach through Miniflux. ✅
- **III. Secrets:** the alert and audit reader show no values. The operator password is a `SECRETS` row, never printed. ✅
- **IV. Per-user isolation:** `--owner` filters by the owner's agents. Alerts name agents to the operator only. ✅
- **V. Approvals:** unchanged. ✅
- **VI. Agent content:** this feature adds its checks. ✅
- **VII. Local-first:** the alert uses the existing push channel, content-free. ✅
- **VIII. Adopt before build:** no new component, and this feature adds the one-module check. ✅
- **X. Executable guarantees:** every part has a negative test, and VI and VIII gain their checks (named in ADR 0026 and `AGENTS.md`). No amendment is needed: principle X asks for one only when a check is weakened. ✅

**Gate: PASS.**

## Project Structure

```text
crates/sesh-gateway/src/
  limits.rs          new: bounded reply reads (R1)
  netaddr.rs         new: the public-address rule, moved from browser/egress.rs (R2)
  alerts.rs          new: refusal windows and the operator push (R5)
  audit.rs           a tap after refused writes; retention calls (R4, R5)
  auth.rs            the login limiter (R6)
  connectors/{mod,feeds,docs}.rs, google.rs, secrets.rs, embed.rs, browser/cdp.rs   reads through limits.rs
  main.rs            connect info on the agent listener; retention and alert tasks
crates/sesh-core/src/lib.rs        ReplyLimits, AuditSettings, feed_allow, login_failures_per_minute
crates/sesh-cli/src/
  audit.rs           new: `sesh audit` and `sesh audit prune` (R3, R4)
  config.rs          [gateway.audit] in sesh.toml (already the gateway table)
  secrets.rs         NTFY_OPERATOR_PASSWORD
  ntfy.rs, up/mod.rs the operator topic and reader
  up/compose.rs      feed_allow relaxation; STEPS gains 2
  doctor/mod.rs      audit-refusals from [gateway.audit]; the retention minimum
crates/sesh-cli/tests/principles.rs   new: VI and VIII checks (R7, R8)
crates/sesh-cli/tests/stack/hardening.rs   new: hardening_stack
crates/sesh-stub-llm/src/main.rs   a fake search reply larger than the limit
deploy/postgres/gateway.sql        audit_prune(), the at index
docs/decisions/0026-hardening.md
```
