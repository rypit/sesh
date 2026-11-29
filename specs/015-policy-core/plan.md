# Implementation Plan: Policy core: connector policies and standing rules

**Branch**: `claude/sharp-ramanujan-6b9nht` | **Date**: 2026-11-29 | **Spec**: [spec.md](spec.md)

## Summary

- **Connector policies:** each connector declares `policies()`, one row per action, with scope fields, a default, whether standing rules are offered, and whether it's safe to repeat (R2). Tests tie the rows to 013's `effects()` and to today's approval behaviour.
- **One decision point:** `calls::gate()` asks `policy::decide()` once a call would ask today. A matching deny refuses, a matching allow runs, and otherwise the call asks (R1, R3).
- **Rules:**
  - stored in Postgres, `policy_rules` (R4): immutable, versioned, revocable, with an optional expiry and a last-matched time;
  - made on the owner's approval page (Always allow, Always deny) or through the gateway's admin API, which `sesh policy` uses (R5);
  - always the agent's owner's. Agents are personal; this feature comes after multi-user support (#25).
- **The approval card in Open WebUI:** the relay adds a card embed for each request asked during a chat reply. The card is the request's own page in compact form, through a grant bound to the user (R6).
- **Constitution:** principle V amended (1.5.0), plus ADR 0023 (R8).

**Depends on**: multi-user support (#25): owners linked to Open WebUI accounts, the relay's owner check, and personal runtimes. Household agents are deferred.

## Technical Context

**Language/Version**: Rust 1.100 (`#![forbid(unsafe_code)]`), SQL, HTML.

**Primary Dependencies**: none new.

**Storage**: `policy_rules` and a card-grant table (`approval_cards`) in the gateway's database, with idempotent migrations and grants for `sesh_gateway`.

**Testing**: unit tests (the policy module, connectors, the approval page, the relay, the CLI); stack steps in `gateway_stack`, `google_docs_stack`, `browser_stack`, `agent_stack` and `isolation_stack` (R9).

**Target Platform**: the household stack.

**Project Type**: gateway and CLI changes.

**Performance Goals**: one indexed lookup per asking call; reads and other calls that don't ask are untouched.

**Constraints**:
- **Default to Ask:** when rules can't be read, the call asks (FR-009).
- **Content-free audit:** addresses are counted, not written (ADR 0016).
- **Agents never reach rules** (FR-012).

**Scale/Scope**: about 12 policy rows, 1 table plus card grants, 3 admin routes, 4 CLI subcommands, 1 page change, 1 relay change.

## Constitution Check

| Principle | Check |
|---|---|
| I. Only the control plane is trusted | All decisions are in the gateway. Rules are made only by a person, on the gateway's page or through its admin API. |
| II. One way out | Unchanged. |
| III. Agents never see secrets | Card grants keep their secrets hashed, with the secret in the URL fragment, as the live view does. |
| IV. Per-user isolation | A rule applies only to its owner's agents, and the tests check another owner's rule never applies. |
| V. Side effects need approval | **Amended:** a standing rule the person created for a declared scope counts as their yes (R8). An ADR records it, and uploads never take standing rules. |
| VI. Agent content never becomes instructions | Rules come only from the person. The model can't create a card or a rule. |
| X. Every guarantee is executable | Unit tests and stack steps for each rule (R9). |

**Gate**: V is changed deliberately, with its amendment and ADR in this feature (T001). Post-design re-check: passes.

## Project Structure

### Documentation

```text
specs/015-policy-core/
├── plan.md, research.md, data-model.md, quickstart.md
├── contracts/
│   ├── policy.md      # connector policy rows, matching, precedence
│   ├── admin-api.md   # /admin/policy routes, sesh policy
│   └── approvals.md   # the page's four choices; the chat card
└── tasks.md
```

### Source code

```text
crates/sesh-gateway/src/policy.rs               # new: Policy, ScopeField, matching, decide(), rule store
crates/sesh-gateway/src/connectors/mod.rs       # Connector::policies(), action_of(), scope_of(); registry tests
crates/sesh-gateway/src/connectors/*.rs, browser/mod.rs   # each connector's rows
crates/sesh-gateway/src/calls.rs                # gate() calls policy::decide()
crates/sesh-gateway/src/approvals/mod.rs        # the `asked` broadcast; card grants
crates/sesh-gateway/src/pages/approve.rs        # Always allow, Always deny; the card page
crates/sesh-gateway/src/pages/policy.rs         # new: /admin/policy routes
crates/sesh-gateway/src/relay.rs                # card embeds
deploy/postgres/gateway.sql                     # policy_rules, approval_cards, grants
crates/sesh-cli/src/policy.rs, main.rs          # sesh policy list|allow|deny|revoke
crates/sesh-cli/tests/stack/{gateway,secrets_google,browser,agent,isolation}.rs
.specify/memory/constitution.md, docs/decisions/0023-standing-rules.md
docs/architecture/solutions-architecture.md, AGENTS.md, README.md
```

**Structure Decision**: New modules `policy.rs` (gateway), `pages/policy.rs` and `policy.rs` (CLI). Everything else extends existing modules. No new component, and the chat path is unchanged, so the diagram stays as it is.

## Complexity Tracking

None. The constitution change is the feature's point, and it is recorded with an ADR.
