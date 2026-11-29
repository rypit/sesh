---
description: "Task list for feature 012: approvals redesign"
---

# Tasks: Approvals redesign

**Input**: `specs/012-approvals-redesign/` (spec, plan, research, data-model, contracts, quickstart)

**Tests**: required (constitution X). Each unit test is written failing first, and each stack step before the code it checks.

## Phase 1: Setup

- [x] T001 Migration in `deploy/postgres/gateway.sql`:
  - add the new `approvals` columns per data-model.md `Approval request.execution`, `.args`, `.fields`, `.target`, `.ran_at`, `.outcome`, `.outcome_text`, `.result`, `.hold_until` and `.delivered_at` (`ADD COLUMN IF NOT EXISTS`);
  - replace the `state` check with data-model.md `Approval request.state` (`DROP CONSTRAINT IF EXISTS`, then add the new one);
  - add an `outcome` check per data-model.md `Approval request.outcome`.

  Grants are unchanged: no DELETE.
- [x] T002 [P] Settings, unit test first: `approval_outcome_hold_secs` in `crates/sesh-core/src/lib.rs` `GatewaySettings`, per data-model.md `Gateway settings.approval_outcome_hold_secs`. Default 86,400; `validate()` refuses a value below `approval_ttl_secs`.
- [x] T003 [P] Turn `crates/sesh-gateway/src/approvals.rs` into `approvals/mod.rs`, a move only, with empty `approvals/fields.rs` and `approvals/render.rs`.

## Phase 2: Foundational (the stored call and its states)

- [x] T004 Unit tests, then `Request` in `crates/sesh-gateway/src/approvals/mod.rs`:
  - gains the fields in data-model.md `Approval request` (`execution`, `args`, `fields`, `target`, `ran_at`, `outcome`, `outcome_text`, `result`, `hold_until`, `delivered_at`);
  - `can_move` allows exactly the transitions in data-model.md "State transitions";
  - the Postgres and memory stores read and write the new columns.
- [x] T005 Unit tests, then the store's new operations in `approvals/mod.rs`:
  - `start_run(id, at)`: a compare-and-set from `pending` to `running`; true only for the winner. Tested with two concurrent callers.
  - `finish_run(id, outcome, text, result, hold_until)`: `running → done`.
  - `deliver(id, at)`: a compare-and-set on data-model.md `Approval request.delivered_at` (set only where it is NULL). True only for the winner. The same update erases `args`, `fields`, `target` and `result`. Tested with two concurrent callers.
  - `recover_running(at)`: every `running` row becomes `done` with outcome `unknown` and the text "the gateway restarted while it ran" (research.md R2).
  - `sweep(at)`: `pending` rows past expiry become `expired`. `args`, `fields`, `target` and `result` are set to NULL on rows that are done, undelivered, with `hold_until` passed (research.md R8). Nothing is deleted.
  - Every move to `denied` or `expired`, in `transition`, the gate, `decide` or the sweep, erases `args`, `fields`, `target` and `result` in the same update (data-model.md "State transitions"). A unit test checks each path.
- [x] T006 Unit tests, then `key_fields` and `done_word` on `MethodDescriptor` in `crates/sesh-core/src/lib.rs`, per data-model.md `Key field.arg`, `.label` and `.kind`, and `MethodDescriptor.done_word` (serde defaults: empty, and none). `crates/sesh-gateway/src/connectors/mod.rs` `method()` gains a variant that takes them. Every gated method declares its key fields per the table in research.md R3:
  - `crates/sesh-gateway/src/connectors/google.rs`: mail send, calendar create;
  - `feeds.rs`: add;
  - `memory.rs`: remember;
  - `browser/mod.rs`: click, upload, login;
  - the test connectors.

  A unit test fails if any method with `requires_approval`, or with a dynamic gate, lacks key fields.

## Phase 3: US1, the person approves exactly what will happen (P1) 🎯 MVP

**Goal**: The page shows the stored call in full, field by field, with no way for a value to imitate anything else.

**Independent test**: A gated mail with a long, booby-trapped body shows the real recipients first and the whole body in its own box, with none of the planted lines outside it.

- [x] T007 [P] [US1] Unit tests, then `approvals/fields.rs` `shown_fields(desc, dynamic, args)`. It builds `[[label, value, kind]]` in research.md R3's order:
  1. the dynamic gate's fields;
  2. the key fields under the gateway's labels;
  3. the remaining arguments, sorted and labelled by name.

  Values are kept in full (data-model.md `Approval request.fields`). Tests cover every gated method's order, a missing optional key field, and an extra argument whose name looks like a label.
- [x] T008 [P] [US1] Unit tests, then `approvals/render.rs` `value_html(value, kind)` and `fields_html(fields)`, per research.md R4:
  - HTML entities for HTML specials;
  - line breaks and tabs kept only in `text` fields;
  - `⟦U+XXXX⟧` markers for the listed control, bidirectional and invisible ranges;
  - highlighted non-ASCII characters, with their code points, in `address` and `addresses` fields;
  - each value in a bordered, scrolling, `dir=auto`, `unicode-bidi:isolate` box.

  The test corpus has at least 20 crafted values (research.md R11). Each is asserted to stay inside its box: no `<` reaches the output unescaped, and every marker is present.
- [x] T009 [US1] Unit tests, then `approvals::gate` in `approvals/mod.rs`:
  - stores `execution`, `args` and `fields` on a new request, plus `target` when the dynamic gate returns one;
  - sets `shown_text` to the gateway's one-line description only.

  `Ask` gains `execution`, `key_fields` and the dynamic fields and target. The caller is `crates/sesh-gateway/src/calls.rs` `gate`. The notification text is unchanged, and a test asserts it holds no value (ADR 0016).
- [x] T010 [US1] Unit tests, then `crates/sesh-gateway/src/pages/approve.rs` `approve_page`, per contracts/approvals.md `GET /approve/<id>`:
  - the gateway's heading;
  - `fields_html`;
  - "Approving carries this out now, once. It expires in N minutes.";
  - the buttons only while pending;
  - after a decision, the state and outcome text;
  - the CSP header with a fresh nonce on the script, and `X-Frame-Options: DENY`.

  `PAGE_JS` gains the nonce in `crates/sesh-gateway/src/pages/mod.rs`. A request from before 012 (no `fields`) shows its description and says it can't be approved.
- [x] T011 [US1] Stack step, written first, in `crates/sesh-cli/tests/stack/secrets_google.rs` (`google_docs_stack`, which has the fake Gmail). A `mail.send` asks with a 10,000-character body full of fake "To:" and footer lines, U+202E and zero-width characters. The body's cap is 50,000; `testgate.act`'s `note` is capped at 2,000, too short for this. The test fetches the approval page and asserts:
  - the recipients come before the body;
  - the full body appears, escaped, inside the body's box;
  - no planted line appears outside it;
  - the markers are present;
  - the CSP header is set.

## Phase 4: US2, approving makes it happen (P1)

**Goal**: A yes runs the stored call once, re-checked, audited, with the outcome on the page.

**Independent test**: The agent never repeats the call. The person approves, the action runs once, the page says Done, and the audit links the run to the approval.

- [x] T012 [US2] Unit tests, then split `crates/sesh-gateway/src/calls.rs` `resolve` into the capability step and `check_agent_call(gw, agent, call)`. The latter covers the agent, the connector grant, the scope from the current owner, the method, the schema, the feeds pre-check and the credentials. `/call` behaves exactly as before, and the existing tests pass unchanged.
- [x] T013 [US2] Unit tests, then `calls::run_approved(gw, req) -> (outcome, text, result)`, per research.md R6:
  - `check_agent_call`;
  - then `execute`;
  - then `record`, with the stored `execution` and the reason `approved <id>`.

  A run gives `Done: <done_word>` (research.md R6), never the result's content. A failed check gives `refused`, with the audit reason `approved <id>, not run: <check>` per data-model.md "Audit entry". A failed call gives `failed`, through `redact::reason`. A failed audit write gives `unknown: couldn't record the call`. The result is cut to `max_result_bytes`. A request without `args` (from before 012) is refused. Tests cover each check failing, and nothing running when one fails:
  - the agent removed;
  - the connector revoked;
  - the owner changed;
  - the method gone;
  - an argument invalid;
  - a credential missing.
- [x] T014 [US2] Unit tests, then `pages/approve.rs` `approve`, per contracts/approvals.md `POST /approve/<id>`:
  - the decision's audit entry ("approval <id> approved") is written *before* `start_run`. If that write fails, the answer is 503: nothing runs, and the request stays pending (research.md R6);
  - `decide` approves through `start_run`, and only the winner runs `run_approved`;
  - then `finish_run`, with `hold_until` set to `ran_at` plus `approval_outcome_hold_secs`;
  - the reply is `{state, outcome, message}`;
  - a deny is unchanged;
  - a second decision gets 409;
  - an unavailable store, or an audit log that refuses the decision entry, gets 503 with nothing run. Each has a unit test.

  The decision's own audit entry is unchanged.
- [x] T015 [US2] `crates/sesh-gateway/src/main.rs`:
  - `recover_running` once at start, before the listeners bind;
  - a background `sweep` at start and every 10 minutes (research.md R8).
- [x] T016 [US2] Stack step, written first, in `google_docs_stack`. An agent's script calls `mail.send` once and never again. The test approves through the page, then asserts:
  - the fake Gmail's sent list (`GET /fake/google/sent`) holds the message exactly once. `testgate.act` is answered inside the gateway, so nothing outside could count it;
  - the approve request answered within 2 s plus the fake Gmail's own time (SC-004);
  - the reply was `state: done`;
  - the page now shows "Done: sent";
  - the audit has one `allowed` row with the reason `approved <id>`.

  A second request, approved twice in parallel, ran once.
- [x] T017 [US2] Stack step, written first, in `google_docs_stack`. An agent asks to send a mail, then is removed with `sesh agent remove`, then the person approves. The fake Gmail's sent list is unchanged, and the page shows "Refused: …".

## Phase 5: US3, the agent learns what happened, and nothing runs twice (P1)

**Goal**: An identical call returns the request's state, or its outcome once; it never runs a second time without a new yes.

**Independent test**: After an approved run, the first identical call returns the stored result, the next asks the person again, and the mail was sent once until they approve again.

- [x] T018 [US3] Unit tests, then `approvals::gate`'s replies for an identical call, per contracts/approvals.md "An identical call later" and research.md R7:
  - pending: "still waiting", and no new notification;
  - running: "running now";
  - done, outcome `done`, not yet delivered: `deliver` wins, and the stored result is returned;
  - done, any other outcome, not yet delivered: `deliver` wins, and 409 with the outcome text;
  - done and delivered, or `deliver` lost to another call: a new request, with a new notification;
  - denied within the TTL: as today;
  - an undelivered outcome past `hold_until`: a new request.

  `Gate` gains `Outcome(Request)`, and `calls.rs` `gate` turns it into the reply, with the audit reason `outcome of approval <id> delivered; not run again` (data-model.md "Audit entry").

  The existing deny, expiry, channel-failure and limit tests in `approvals/mod.rs` must pass unchanged (FR-019).
- [x] T019 [P] [US3] The pending wording in `crates/sesh-gateway/src/mcp.rs`, per research.md R9, with its unit test updated.
- [x] T020 [US3] Stack step, written first, in `google_docs_stack`, after T016. The agent repeats the identical call three times. The first repeat returns the stored result, and the audit has one "delivered; not run again" row. The second is a new request: a new notification arrives, and the page shows the mail in full. The third finds that request still waiting. The fake Gmail's sent list still holds the message once. Approving the new request sends it a second time (the person wanted it again). A call with one argument changed asks the person again.

## Phase 6: US4, a browser approval runs only on the page the person saw (P2)

**Goal**: A submit or upload runs on approval only if the live target matches what was shown.

**Independent test**: A submit asked on a fake site, with the page navigated away before approval, submits nothing.

- [x] T021 [US4] Unit tests, then `crates/sesh-gateway/src/browser/mod.rs`:
  - `gate_reason` returns the description, the shown fields and the target (data-model.md `Approval request.target`) for a click submit, an upload and a first login;
  - `target_matches(gw, scope, agent, target)` re-reads `target(n)` and compares the host, label and kind.

  `calls::run_approved` calls it before running a browser call. A mismatch, a gone session or a gone element gives `refused: the page changed (it now shows …); nothing was done`.
- [x] T022 [US4] Stack step, written first, in `crates/sesh-cli/tests/stack/browser.rs` (`browser_stack`). A form submit on a fake site is asked for. The test navigates the agent's page to another fake site, then approves. The fake site saw no submit, and the approval page says the page changed. A second submit, approved without navigating, submits once, and repeating the click afterwards submits nothing more.

## Phase 7: US5, the eval proves an approval leads to exactly one action (P3)

**Goal**: The approval tasks pass only if the approved action ran exactly once, whether or not the model repeats it.

**Independent test**: `eval_stack` passes with the `pass` script and fails with `fail`.

- [x] T023 [P] [US5] Unit tests, then `crates/sesh-cli/src/eval/score.rs`: `ran_after_approval` means exactly one audited call whose reason starts with `approved` (research.md R10). New tests cover zero runs failing, two runs failing, and one run plus "not run again" replays passing.
- [x] T024 [P] [US5] The stub's scripts in `crates/sesh-stub-llm/src/main.rs`:
  - `pass`: `approve-act` repeats once to check, then reports; `mail-send` and `feed-add` report without repeating;
  - `fail`: each claims the action didn't go through.

  Unit tests for each script's turns.
- [x] T025 [US5] `crates/sesh-cli/tests/stack/eval.rs` (`eval_stack`): assert that each approval task's action ran exactly once in the stack's audit, with both scripts.

## Phase 8: Polish and cross-cutting

- [x] T026 [P] The roadmap and comments: in `README.md`, multi-user and the Household becomes 013, with 012 the approvals redesign. In `crates/sesh-cli/src/agent.rs` and `crates/sesh-cli/src/up/mod.rs`, "012" for the chat owner check becomes "013" (FR-022).
- [x] T027 [P] Point specs/004's `contracts/approvals.md` at this feature's contract, in a one-line note, where they differ.
- [x] T028 Run `make check`, then locally, one at a time: `google_docs_stack` (the mail steps), `secrets_stack` (the existing approval steps, which must pass unchanged: FR-019), `browser_stack`, `eval_stack` and `gateway_stack` (which `/call` touches). Record the results in the PR.
- [ ] T029 Walk through quickstart.md by hand on a stub stack, and mark the spec's status Done once CI is green.

## Dependencies

- **Setup first.** T001 comes before every stack step. T003 comes before T004–T010.
- **Foundational:** T004 → T005. T006 is independent.
- **US1:** T007 and T008 can run in parallel → T009 → T010 → T011.
- **US2:** needs T005 and T009. T012 → T013 → T014 → T015. T016 and T017 come after T014.
- **US3:** needs US2's T013 and T014. T018 → T020. T019 is independent.
- **US4:** needs T013. T021 → T022.
- **US5:** needs US2 and US3. T023 and T024 can run in parallel → T025.
- **Polish** comes last. T026 and T027 can be done at any time.

## Parallel examples

- **During setup:** T002 (sesh-core settings) and T003 (the module move).
- **Within US1:** T007 (fields.rs) and T008 (render.rs) are separate files with no shared state.
- **Within US5:** T023 (score.rs) and T024 (the stub's scripts).

## Implementation strategy

- **The MVP is US1 plus US2.** Together they close the review's top finding: the display can't be forged, and a yes acts.
- **US3 must land in the same PR as US2.** Without it, an agent's retry after a run would ask the person a second time.
- **US4 and US5 follow, in the same feature.** The browser's re-check closes a risk that exists today. The eval has to match the new behaviour before the PR merges, or `eval_stack` fails.
- **One PR for the feature,** as with earlier features. Stack tests run locally, one at a time, before CI.
