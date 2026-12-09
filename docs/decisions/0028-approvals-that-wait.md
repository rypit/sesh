# 0028. A gated call's reply waits for the person, and later outcomes come unasked

- **Status**: Accepted
- **Date**: 2026-11-30
- **Feature**: specs/021-approvals-that-wait
- **Supersedes / Amends**: ADR 0007 (what a gated call's reply says); ADR 0018 (how an outcome is delivered)
- **Amended by**: ADR 0043 (decisions 13, 19: an ask the chat's run didn't see answered starts a background run in that chat carrying the notice when it is approved or provided; a declined or expired ask's notice waits for the next run)

## Context

Since ADR 0018 the gateway carries out an approved call itself, but the
agent learns the outcome only by repeating the identical call (#51). On a
small local model that is unreliable: it gives up, claims success, or
asks the person twice. The person is usually in the chat and approves
within seconds (the card, specs/015).

MCP's elicitation lets a server ask the client for the person's input.
In sesh the client is the agent's runtime, which is untrusted, so an
answer that comes back through it can never be the person's decision
(constitution V, #60).

## Decision

1. **The reply waits, the script doesn't.** When a script made gated
   calls, the gateway's `execute` reply waits, after the script has
   finished, up to `approval_wait_secs` (default 60, at most 240, 0 for
   off) for each request to be decided and carried out. The script's
   deadline is unchanged.
2. **One answer.** Decided requests come back in the same reply, each with
   its outcome and, for done, the call's result, and count as delivered.
   Undecided ones are reported as pending, as before.
3. **Notices.** Every `execute` reply first carries the calling agent's own
   requests decided since, once each (a compare-and-set on
   `delivered_at`, now also for denied and expired requests). A notice is
   the delivery: repeating the call afterwards asks the person again.
   Repeating it before still collects the outcome, as before.
4. **URL elicitation as a courtesy.** During a wait, a client that declared
   URL-mode elicitation is sent the request's status page on the
   approvals listener: the call, the agent and its state, with no secret
   and no way to decide. Its answer is ignored; "elicitation complete"
   follows the decision. Form mode is never sent.

## Alternatives

- **Pause the script at the gated call:** the executor's deadline, its
  single-threaded workerd and the capability's lifetime all fight it, and a
  short script would hold a runtime turn and an executor for minutes.
- **Send the approval link (with its secret) as the elicitation URL:** the
  untrusted runtime could approve its own request. Rejected.
- **Form-mode elicitation for the decision:** the answer comes back through
  the runtime. Rejected.

## Consequences

- An agent hears the outcome of a gated call without repeating it, in the
  same reply when the person is quick, or in its next reply otherwise.
- A reply can take up to `approval_wait_secs` longer. The agent runtime
  allows 300 s per call; Open WebUI's upstream timeout is 5 minutes.
- The eval suite gains `approve-no-repeat`; its gateway waits 5 s so the
  older approval tasks keep their shape.
- `rmcp`'s `elicitation` feature is on (it adds the `url` crate).
- MCP 2026-07-28 forbids server-to-client requests; a client on it gets no
  elicitation (the send fails and is ignored), and the wait works the same.
  The runtime speaks 2025-11-25.
