---
description: "Task list for feature 018: Open WebUI hardening"
---

# Tasks: Open WebUI hardening

**Input**: `specs/018-webui-hardening/` (spec, plan, research, data-model, contracts, quickstart)

**Tests**: required (constitution X). Each unit test is written failing first, and each stack step before the code it checks.

## Phase 1: Setup

- [x] T001 Write ADR `docs/decisions/0025-open-webui-hardening.md` (amends ADR 0012 and ADR 0014): the relay's plain-reply allowlist and request filter (research R1, R2), the pinned settings and why each (R3), built-in tools off on sesh's model entries (R4), the content-security policy (R5), the `webui-features` check (R6), and the alternatives rejected.

## Phase 2: Foundational

None: the three stories touch separate code.

## Phase 3: User Story 1 - only the gateway decorates a chat (P1)

**Goal**: a runtime's reply reaches Open WebUI as plain text only; Open WebUI's tools never reach the runtime.

**Independent test**: the relay's hermetic test (T003) passes: every kind of runtime content is dropped and audited, the live window still appears once.

- [x] T002 [US1] Unit tests first, then the reducer in `crates/sesh-gateway/src/relay/reply.rs` (data-model.md "Plain reply"): `reduce_event(&[u8]) -> (Option<Vec<u8>>, Vec<Kind>)` for one SSE event and `reduce_json(&Value) -> (Value, Vec<Kind>)` for a non-streamed reply. Table-driven tests, one row per field in research R1: `event` of each type, `selected_model_id`, `tool_calls`, `images`, `annotations`, a Responses-API `response.*` item, an unknown field, non-string `content`, `error`, `usage`, `[DONE]`, comments, `event:`/`id:`/`retry:` lines, CRLF, and invalid JSON.
- [x] T003 [US1] Hermetic test first (an axum fake upstream inside the test, `crates/sesh-gateway/src/relay.rs` tests), then wire it in `crates/sesh-gateway/src/relay.rs` per contracts/relay.md:
  - the request: refuse a body that isn't a JSON object (400, audited); remove `tools`, `tool_choice`, `functions`, `function_call`, `parallel_tool_calls`;
  - the streamed reply: reduce each whole event (the existing `Events` splitter) before forwarding; add the live window after reducing;
  - the non-streamed reply: reduce it; a non-2xx reply becomes `{"error": {"message": …}}` with its status;
  - the audit: one row per dropped kind when the reply ends (data-model.md "Dropped-content audit row").

  Test cases: every kind split across chunks reaches Open WebUI as text only; an embed imitating the gateway's live page is dropped; the live window still appears once when the browser is used; a request with `tools` reaches the upstream without them; a non-object body is refused and never sent; audit rows carry kinds and counts and no content.

## Phase 4: User Story 2 - Open WebUI has no way out of its own (P1)

**Goal**: Open WebUI's own routes are pinned off, no model gets built-in tools, and `sesh doctor` checks it.

**Independent test**: `sesh doctor` passes `webui-features` on a fresh stack and fails, naming it, when any pin is turned on.

- [x] T004 [P] [US2] Tests first, then `PINS` in `crates/sesh-cli/src/webui.rs` (data-model.md "Pin") and the reference list `crates/sesh-cli/src/webui/switches.txt`. Tests: every pin is set in `deploy/compose.yaml`'s `open-webui` environment with its value; every switch in the reference list is pinned or listed as left alone with a reason. Then add the pins to `deploy/compose.yaml`.
- [x] T005 [P] [US2] Tests first (`FakeHttp`), then in `crates/sesh-cli/src/webui.rs`: `sync` writes each model entry it grants (each agent with a runtime, and `agent-main`) through `/api/v1/models/model/update` with data-model.md "Model entry meta" and the same grants.
- [x] T006 [US2] Tests first (`FakeHttp`, one failing case per pin, per connection kind, per Tool, per model entry with built-in tools on, per sharing permission, for the policy, and for each unreadable endpoint), then the check in `crates/sesh-cli/src/doctor/webui.rs` per contracts/doctor.md, run by `run_with` in `crates/sesh-cli/src/doctor/mod.rs`. Add a `headers` field to `Reply` in `crates/sesh-cli/src/host/http.rs` (and `FakeHttp`) so the check can read the policy. Update the doctor's existing fakes so a healthy stack still passes.
- [x] T007 [US2] Stack test first, in `crates/sesh-cli/tests/stack/agent.rs` (`agent_stack`): `webui-features` passes after `sesh up`; turning Channels on through the admin API makes it fail naming `ENABLE_CHANNELS`, and restoring it passes; a chat through the relay whose request carries `tools` reaches the stub offering only the gateway's tools.

## Phase 5: User Story 3 - a reply can't leak data through an image (P1)

**Goal**: replies can't make the browser load outside images, media or frames.

**Independent test**: Open WebUI serves the policy; quickstart.md step 5 by hand.

- [x] T008 [US3] Tests first, then `content_security_policy(approvals_base_url)` in `crates/sesh-cli/src/webui.rs` (research R5: the approvals origin, not its path), passed to Compose as `SESH_WEBUI_CSP` by `compose_for` in `crates/sesh-cli/src/main.rs`, and set as `CONTENT_SECURITY_POLICY: ${SESH_WEBUI_CSP:?run sesh up}` in `deploy/compose.yaml`. Add `SESH_WEBUI_CSP` to the known Compose variables in `crates/sesh-cli/src/secrets.rs`.
- [x] T009 [US3] Stack step in `agent_stack`: Open WebUI's `/` carries exactly the policy (the doctor's policy item from T006 covers it in every run).

## Phase 6: Polish

- [x] T010 Update `docs/architecture/solutions-architecture.md` (the Open WebUI row's key configuration, the security model's note on the relay) and `AGENTS.md` (one line: the relay passes only plain replies; Open WebUI's ways out are pinned in `webui::PINS`). Diagram unchanged.
- [x] T011 Bring research.md R5/R6, contracts/doctor.md and spec FR-007 in line with what was built (the policy as a Compose variable; skill sharing checked as permissions, since the admin can't list other people's skills).
- [x] T012 `make check`; then `make stack-test STACK_TESTS=agent_stack` where Docker is available.

- [x] T013 After main's schema versions (specs/017, ADR 0024) merged: the `dropped` outcome becomes schema 2, `deploy/postgres/steps/2.sql`, with `SCHEMA_VERSION = 2` in `crates/sesh-core/src/lib.rs` and the step in `STEPS` (`crates/sesh-cli/src/up/mod.rs`); `gateway.sql` keeps making the newest schema.

## Dependencies

- T001 first (the ADR records the decisions the code follows).
- US1 (T002 → T003), US2 (T004, T005 → T006 → T007) and US3 (T008 → T009) are independent; T009 and T006 share the policy function from T008, so T008 comes before T006's policy item.
- Polish last.

## Parallel examples

- T004 and T005 touch different parts of `webui.rs` and `deploy/compose.yaml`; T002 is in the gateway crate. All three can run together.

## Implementation strategy

US1 first: it closes the widest gap (Open WebUI running tools for an agent). Then US3's policy (small, and T006 uses it), then US2.
