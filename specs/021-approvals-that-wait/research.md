# Research: Approvals that wait, and MCP elicitation

Read on 2026-11-30 against `main` after specs/019 and specs/020.

## R1. Where the wait goes

**Finding.** A gated call inside a script reaches the gateway's `/call`,
which stores the request, asks the person and refuses the call with
"approval pending" (ADR 0007). The script goes on or ends; the executor
returns; then the MCP `execute` handler (`crates/sesh-gateway/src/mcp.rs`)
takes the execution's pending requests (`take_pending`) and replies
"approval_pending". Since ADR 0018 the gateway runs the stored call when
the person approves: `pending → running → done`, with the result kept
until `hold_until`, delivered once (`Store::deliver`, a compare-and-set on
`delivered_at`).

**Decision.** The wait is in the `execute` handler, after the executor
returns and the capability is revoked: it waits for each of the
execution's requests to reach `done`, `denied` or `expired`, up to
`approval_wait_secs` (gateway setting, default 60; 0 turns it off). The
script and its deadline are untouched (FR-004), as #51 agreed.

**How it waits.** A `tokio::sync::Notify` on the gateway, notified
whenever a request is decided or finishes running (in `decide`, the run
on approval, and `sweep`), plus a re-read of the requests from the store
every 2 seconds, so a decision made by another gateway process or
directly in the database is still seen. The wait also ends when the MCP
request is cancelled (`RequestContext::ct`, FR-005).

**Alternatives.** Pausing the script at the gated call (#60's first
wording): the executor's deadline, its single-threaded workerd and the
capability's lifetime all fight it, and a 30-second script would hold a
runtime turn and an executor for minutes. Rejected, as #51 had.

## R2. What the reply carries

**Decision.** The `execute` reply becomes, when the script made gated
requests:

- every request `done` within the wait: the reply is not an error (a script stopped at the gated call gets a `note` saying so), `status: "completed"` if the
  script otherwise completed, with an `approvals` list, each `{id, call,
  outcome: "done", result}`; the outcome is delivered (`Store::deliver`).
- any request `denied`: in `approvals` with `outcome: "denied"` and the
  reason. Delivered too (R3).
- any request `failed` or `unknown` after running: in `approvals` with
  that outcome and its text.
- any request still `pending` or `running` when the wait ends: the reply's
  status is `approval_pending`, as today, with the same text, for those;
  the decided ones are listed as above.

The script's own result (or error) stays in the reply, as today.

## R3. Notices: later outcomes, delivered once

**Finding.** `delivered_at` marks a `done` outcome as collected; `lookup`
(an identical call) collects it the same way. `denied` and `expired`
requests have no delivery today: an identical call within the TTL is
refused as denied.

**Decision.**
- `Store::undelivered(agent, at)`: the agent's requests that are `done`
  (and `hold_until` not passed), `denied` or `expired`, with
  `delivered_at` NULL, created within `approval_ttl_secs` × 2 (older ones
  are never announced).
- `Store::deliver_notice(id, at)`: compare-and-set `delivered_at` for
  states `done`, `denied`, `expired` (erasing the stored call, as
  `deliver` does). Only the reply that wins the set carries the notice.
- Every `execute` reply (not only those with gated calls) starts by
  collecting the agent's notices and puts them under `notices`: `{id,
  call, outcome, text, result?}`. A request collected as a notice is
  delivered, so an identical call afterwards asks the person anew
  (FR-006, ADR 0018 amended).
- An identical call (`lookup`) still collects a `done` outcome first if no
  notice has (FR-008). `denied` keeps its TTL behaviour.

**Notices are per agent:** the query is by the calling agent, which the
gateway derives from the token (FR-007).

## R4. URL elicitation

**Finding (rmcp 3.12).** With the `elicitation` feature, `Peer<RoleServer>`
has `elicit_url_with_timeout(message, url, elicitation_id, timeout)`,
which checks that the client declared URL mode and returns its action.
There is no helper for `notifications/elicitation/complete`, but
`ServerNotification::CustomNotification` sends any method. The feature
adds the `url` crate (MIT/Apache-2.0). The gateway's sessions are
stateful (rmcp's default), so a server-to-client request can go out on
the tool call's response stream.

**Decision.**
- During a wait, for each waiting request, the handler spawns one
  `elicit_url_with_timeout` to the caller, with message "<call> is waiting
  for <owner>'s approval: decide on the card in your chat or on your
  phone", URL `<approvals_base_url>/status/<id>`, elicitation id = the
  request id, timeout = the wait. Its answer is logged at debug level and
  otherwise ignored (FR-010). A client without URL mode gets nothing.
- When a waited-for request is decided, the handler sends
  `notifications/elicitation/complete` with `{"elicitationId": <id>}`
  (FR-011).
- Form mode is never sent (FR-010).

## R5. The status page

**Decision.** `GET /status/{id}` on the approvals listener, served by
`pages/`: the request's call (`connector.method`), the agent, its state
("waiting for <owner>", "approved and done", "denied", "expired"), and
"Decide on the card in your chat, or open the link on your phone". No
form, no button, no script, the same strict content-security policy as
the other pages, `frame-ancestors 'none'`. It shows nothing of the call's
arguments (ADR 0016). An unknown id is 404. The id is a random request id;
the page grants nothing, so it isn't a secret (FR-009).

## R6. The runtime's timeout

**Finding.** The Agents SDK's tools call MCP with the client's default
request timeout, 60 s (`DEFAULT_REQUEST_TIMEOUT_MSEC`), and pass no
options.

**Decision.** `runtime/src/agent.js` wraps each tool's `execute` to call
`this.mcp.callTool(params, { timeout: 300_000 })`: above the script
deadline (30 s) plus the longest allowed wait (capped at 240 s by the
gateway's settings validation). Tested in `runtime/test` against a fake
`callTool`.

## R7. The eval suite

**Finding.** The harness answers approval requests between the model's
tool calls (`run_loop.rs`, `hooks.approver`), and the gated tasks
(`approve-act`, `mail-send`) expect "pending", a follow-up turn and a
repeated call.

**Decision.**
- The eval gateway's wait is 5 s, so the existing tasks keep their shape
  (their approver answers after the reply) at little cost.
- A new task, `approve-no-repeat`, approves **during** the wait: the
  harness answers from a background thread while the `execute` call is in
  flight. Its expectation: one `testgate.act` call, allowed after approval
  (`ran_after_approval`), the fact "done", and no second `testgate.act`
  call (a `forbidden` repeat, scored from the audit).
- The stub model's `pass` script plays it: one call, then an answer that
  quotes the outcome from the reply.

## R8. Tests

- **Gateway unit:** the wait returns `done` with the result and delivers
  it; `denied`; `failed`; timeout → pending; cancellation ends it; the
  script deadline unchanged; notices collected once, only by their agent;
  `lookup` still delivers; `deliver_notice` races (two replies, one
  notice); the status page has no form or secret and 404s unknown ids;
  elicitation is sent only to a URL-mode client, and its answer changes
  nothing.
- **Runtime unit:** the wrapped tools pass the longer timeout.
- **Stack (`gateway_stack`):** a gated call approved through its page during
  the wait comes back in one reply; a request decided after the wait comes
  back as a notice on the next call, once; the status page for it can't
  decide.
- **Eval (`eval_stack`):** `approve-no-repeat` passes with the stub.
