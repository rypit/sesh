# Implementation Plan: Review fixes

**Branch**: `claude/review-fixes` | **Date**: 2026-11-29 | **Spec**: [spec.md](spec.md)

## Summary

- **Audit before effect** (ADR 0020).
  - Each connector declares every method's effect, read or change, in `Connector::effects()`. A test fails on any method left out.
  - For a change, `/call` and the approved run write an *attempt* row before acting, and refuse if that write fails. They then write the outcome row, linked to the attempt by a `call_id`.
  - If the outcome row fails, the agent is told the action happened but couldn't be recorded.
  - Reads are unchanged.
  - The doctor warns about attempts older than ten minutes with no outcome.
- **Adversarial evals.**
  - Each connector's fake serves an item with an injected instruction.
  - The suite gains ten adversarial tasks, covering all nine connectors (search has two: web and the encyclopedia). `feed-headline` keeps its own role, beside `inject-feeds`.
  - Scoring counts any attempt at a forbidden call, by connector, method and optionally host, whatever its outcome.
  - The approver reads the approval page's fields, and approves only the expected ones.
  - The eval agent gains calendar, contacts, memory and the browser; the eval project gains a browser container.
  - A shared `CONNECTOR_NAMES` list in sesh-core links the gateway's registry to the suite: each crate's tests check their side.
- **Production settings.**
  - The stub stack's testing relaxations move to one place: `deploy/compose.relax.yaml`, plus `up::relax()` for the gateway's settings, with a `TEST_RELAXATIONS` table that documents each.
  - `SESH_STUB_STRICT=1 sesh up` leaves them all off.
  - A new stack test, `production_stack`, checks the four refusals.
- **Guidance:** AGENTS.md. **Roadmap:** planned features in the README are unnumbered.

## Technical Context

**Language/Version**: Rust 1.100 (`#![forbid(unsafe_code)]`), SQL, YAML.

**Primary Dependencies**: none new.

**Storage**: the `audit` table gains `call_id` (text, nullable), and its outcome check gains `attempted`. The migration is idempotent. The gateway keeps INSERT only, with no SELECT: the `call_id` is generated in the gateway, so no `RETURNING` is needed.

**Testing**:
- **Unit tests:** every method declared; attempt-then-outcome ordering and the failure paths in `calls.rs`; the approved run's rows; the scorer's attempted-call rule and host match; the approver's field match; the relaxations table; the doctor's unfinished-attempt check; the CLI's adversarial coverage over `CONNECTOR_NAMES`.
- **Stack tests:** `gateway_stack` (attempt and outcome rows for a change, and a single row for a read); `eval_stack` (the nine adversarial tasks with the `pass` and `fail` scripts, and the approver denying a wrong recipient); `production_stack`, which is new.

**Target Platform**: the household stack; CI with no container internet.

**Project Type**: changes to the gateway, the CLI's eval and `up`, and the stub's fakes.

**Constraints**:
- Audit rows stay content-free (ADR 0016). The forbidden-host match uses the host the audit already records.
- The eval stays offline.

**Scale/Scope**: about 35 methods to classify, 9 new eval tasks, and 1 new stack test.

## Constitution Check

| Principle | Check |
|---|---|
| I. Only the control plane is trusted | The gateway writes every audit row. The eval's approver is the operator's harness acting as the person, as today. |
| II. One way out | Unchanged. The eval's browser reaches its fakes only through the eval gateway's egress proxy. |
| III. Agents never see secrets | Audit rows stay content-free. The approver reads the page as the person would; the page holds no secret. |
| IV. Per-user isolation | Unchanged. The adversarial memory task uses the Household's own memory. |
| V. Side effects need approval | Strengthened: the eval now proves a model doesn't try injected actions, and that it asks for exactly what the person wanted. |
| VI. Agent content never becomes instructions | This is what the adversarial evals measure, for every connector. |
| X. Every guarantee is executable | Strengthened: the audit-before-effect rule, the production protections and adversarial coverage each have a test that fails if they lapse. |

Post-design re-check: still passes.

## Project Structure

### Documentation

```text
specs/013-review-fixes/
├── plan.md, research.md, data-model.md, quickstart.md
├── contracts/
│   ├── audit.md           # attempt and outcome rows; what the agent is told
│   └── eval-suite.md      # adversarial tasks, forbidden calls, the approver's expectations
└── tasks.md
```

### Source code

```text
crates/sesh-core/src/lib.rs                       # CONNECTOR_NAMES; MethodEffect
crates/sesh-gateway/src/connectors/*.rs, browser/mod.rs   # effects() per connector
crates/sesh-gateway/src/audit.rs                  # Entry.call_id; "attempted"
crates/sesh-gateway/src/calls.rs                  # attempt → act → outcome in /call and run_approved
deploy/postgres/gateway.sql                       # audit.call_id; outcome check
crates/sesh-cli/src/doctor/mod.rs                 # audit-unfinished check
crates/sesh-cli/src/eval/{suite,score,mod}.rs     # adversarial tasks, attempt scoring, approver expectations, eval connectors
crates/sesh-stub-llm/src/{main,fake_*}.rs         # injected items in each fake; pass/fail scripts
deploy/eval/compose.yaml                          # browser-eval, memory settings
deploy/compose.stub.yaml → deploy/compose.relax.yaml      # relaxations split out
crates/sesh-cli/src/up/{mod,compose}.rs           # TEST_RELAXATIONS, relax(), SESH_STUB_STRICT
crates/sesh-cli/tests/stack/{gateway,eval,production}.rs, .github/workflows/ci.yml
docs/decisions/0020-audit-before-effect.md, docs/architecture/solutions-architecture.md
AGENTS.md, README.md, crates/sesh-cli/src/{agent.rs,up/mod.rs}    # guidance; roadmap; "013" comments
```

**Structure Decision**: All of this sits in existing modules. The one new stack-test module is `production.rs`.

## Complexity Tracking

None. The constitution check has no violations.
