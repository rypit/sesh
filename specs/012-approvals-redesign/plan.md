# Implementation Plan: Approvals redesign

**Branch**: `claude/approvals` | **Date**: 2026-11-29 | **Spec**: [spec.md](spec.md)

## Summary

- **The request stores the call.** An approval request stores:
  - the exact arguments;
  - the execution it came from;
  - the fields the person is shown, already chosen and labelled by the gateway;
  - for a browser call, the page target as shown.

  Approving moves the request from *pending* to *running* in one atomic step, which guarantees at most one run.
- **The page shows the call in full.** It renders the stored fields itself, never a block of text:
  - each value in its own labelled box, in full;
  - control, bidirectional and invisible characters shown as visible markers;
  - non-ASCII characters flagged in addresses.
- **The approve handler runs the call.** The gateway re-checks the call as if the agent were making it, through the same code as `/call`. It then runs and audits it, and stores the outcome until the agent collects it, once, or for at most 24 hours. A browser call first re-checks its target (research R5).
- **An identical call returns the outcome, once.** `/call` returns the request's state ("still waiting", denied) or its outcome (the result, failed or unknown) instead of running again. The outcome is delivered once; after that the same call is a new request, and the person is asked again.
- **Changes around the approval:**
  - The pending reply tells the agent the gateway carries the action out.
  - The eval scores "approved and ran exactly once".
  - The roadmap's multi-user entry becomes 013.
- **ADR 0018** amends ADR 0007. The architecture text changes; the diagram doesn't, because no component or connection changes.

## Technical Context

**Language/Version**: Rust 1.100 (`#![forbid(unsafe_code)]`), SQL, and the page's inline HTML and JS (served by the gateway).

**Primary Dependencies**: none new.

**Storage**: the `approvals` table gains these columns:
- `execution`, `args`, `fields`, `target`;
- `result`, `outcome`, `outcome_text`;
- `ran_at`, `hold_until`, `delivered_at`.

Its states gain `running` and `done`. The migration is idempotent: `ADD COLUMN IF NOT EXISTS`, then the state constraint dropped and re-added.

**Testing**:
- unit tests for:
  - field selection and labels;
  - the renderer, with at least 20 crafted values;
  - the state machine and its compare-and-set;
  - the gate's replies for each state;
  - the re-checks;
  - the browser target match;
  - delivering the outcome once, and the erase sweep;
  - the eval's scoring of exactly one run;
- stack tests:
  - `google_docs_stack` gains run-on-approval, repeats, a forged body, and an agent removed before approval, counted by the fake Gmail's sent list;
  - `secrets_stack`'s existing approval steps pass unchanged;
  - `browser_stack` gains a changed page;
  - `eval_stack` checks the new scoring against the stub scripts.

**Target Platform**: the household stack (Linux, Compose); CI with no container internet.

**Project Type**: changes to the gateway service and the CLI's eval.

**Performance Goals**: the action starts within 2 s of the person tapping Approve (SC-004). The run happens inside the approve request, so the page can show the outcome.

**Constraints**:
- No content in the audit log or notifications (ADR 0016).
- Stored arguments are erased when the outcome is delivered, or 24 hours after the run at most.
- The gateway role still can't delete rows (ADR 0007), so it erases them with `UPDATE`.

**Scale/Scope**: one household, tens of approvals a day; the approval limits are unchanged.

## Constitution Check

| Principle | Check |
|---|---|
| I. Only the control plane is trusted | Only the gateway stores and runs the call; the page is served by the gateway on `:7002` as today. |
| II. One way out | The approved call runs through the same connector code and checks as `/call`. There's no second route to a resource. |
| III. Agents never see secrets | The re-checks read credentials as `/call` does. Outcomes and audit reasons carry no secret: the reason passes through `redact::reason`. |
| IV. Per-user isolation | The scope comes from the agent's owner at run time, not from what was stored (FR-010). The browser session is the owner's. |
| V. Side effects need approval | Strengthened: the person approves exactly what runs, shown in full, and it runs only on their yes. The gateway still writes every label and the page's wording. |
| VI. Agent content never becomes instructions | Argument values are rendered as escaped, marked-up data in bounded boxes. They never become markup, labels or page text. |
| Build vs adopt | Nothing new is adopted. |

Post-design re-check: still passes. ADR 0018 records the one reversed decision: ADR 0007 had rejected "the gateway re-runs the call itself after approval".

## Project Structure

### Documentation (this feature)

```text
specs/012-approvals-redesign/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── approvals.md      # the page, the agent's replies, the outcome
└── tasks.md              # /speckit-tasks
```

### Source code

```text
crates/sesh-core/src/lib.rs              # MethodDescriptor.key_fields; GatewaySettings.approval_outcome_hold_secs
crates/sesh-gateway/src/
├── approvals.rs                         # Request (new fields), states, gate() replies, decide() → running, recover, sweep
├── approvals/fields.rs                  # choosing and labelling the shown fields (new)
├── approvals/render.rs                  # the value boxes, character markers (new)
├── calls.rs                             # check_agent_call (shared by /call and the run), run_approved
├── pages/approve.rs                     # the page from fields; approve runs the call and shows the outcome
├── browser/mod.rs                       # gate_reason returns the target; target_matches
├── connectors/*.rs                      # key_fields per gated method
├── mcp.rs                               # the pending wording
└── main.rs                              # recover running requests at start; the erase sweep
deploy/postgres/gateway.sql              # approvals columns and states
crates/sesh-cli/src/eval/{suite,score}.rs and crates/sesh-stub-llm/src/main.rs   # scoring and scripts
crates/sesh-cli/tests/stack/{secrets_google,browser,eval}.rs                     # stack steps
docs/decisions/0018-approvals-run-the-stored-call.md
docs/architecture/solutions-architecture.md
README.md, crates/sesh-cli/src/{agent.rs,up/mod.rs}                              # 012 → 013 for multi-user
```

**Structure Decision**: The work stays in the existing modules. `approvals.rs` becomes `approvals/`, because the field selection and the renderer are new, separately testable pieces.

## Complexity Tracking

None. The constitution check has no violations.
