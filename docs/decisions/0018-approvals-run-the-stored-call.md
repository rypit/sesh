# 0018. Approvals show the stored call in full, and the gateway runs it on approval

- **Status**: Accepted
- **Date**: 2026-11-29
- **Feature**: specs/012-approvals-redesign
- **Supersedes / Amends**: ADR 0007, decision 1 (the agent re-runs the call after approval) and its rejected alternative "the gateway re-runs the call itself"

## Context

An outside review (issue #17) found three problems with approvals as ADR 0007 built them.

- **The person approves a prefix, not the call.** Each value is cut to 200 characters, and the whole text to 1,500. Yet the page says "Approving runs it once, exactly as shown."
- **An agent can forge the approval text.** Values keep their line breaks and only quotes are escaped. Keys are sorted, so `body` comes before `cc`, `subject` and `to`. A mail body can therefore draw fake recipient lines, or a fake footer, inside the page's one text block.
- **A yes doesn't make anything happen.** The model must repeat the identical call before the approval expires. A small local model often doesn't, and then the person has approved an action that never runs.

ADR 0007 rejected having the gateway run the call itself, because "it would act without the agent, and the agent would never see the result". Constitution V requires the person's yes on the actual side effect, with text the gateway writes.

## Decision

1. **The request stores the call.** It holds the exact arguments and the execution that asked. It also holds the fields the person is shown: chosen and labelled by the gateway when the request is made, from each method's declared key fields, recipients first for mail. For a browser click or upload, it holds the page target as shown (site, label, kind, element number).
2. **The page shows the stored fields in full.** Each value goes in its own bounded, direction-isolated box. Control, bidirectional and invisible characters are shown as visible markers. Non-ASCII characters in addresses are flagged. The page sends a strict Content-Security-Policy. The notification stays content-free (ADR 0016).
3. **Approving runs the stored call, at most once.**
   - The decision moves the request from *pending* to *running* in one compare-and-set.
   - The gateway then checks the call again, through the same code as `/call`: the agent exists and holds the connector, the scope comes from its current owner, and the method, schema, feeds pre-check and credentials all pass. Then it runs the call and audits it as an approved call ("approved <id>").
   - The outcome (done, refused, failed or unknown) is stored and shown on the page.
   - A request still *running* when the gateway starts becomes *unknown*. It is never re-run.
4. **The agent sees the outcome by repeating the call, once.** An identical call returns the request's state, with no second run and no second notification:
   - waiting, or running;
   - denied;
   - the stored result, or the failure, delivered once.

   Delivery is a compare-and-set, so only one call gets the outcome. After that the request is closed: an identical call is a new request, and the person is asked again. An outcome nobody collects is kept for at most 24 hours (`approval_outcome_hold_secs`). The audit records the delivery as "outcome of approval <id> delivered; not run again". An execution id can't do this job: every turn is a new execution, and no conversation id reaches the gateway.
5. **A browser approval runs only on the page the person saw.** The live page's target must have the same site, label and kind at the same element number. Otherwise nothing runs, and the outcome says the page changed. The target is part of the call's identity, so the same element number on another page is never matched to an earlier request; a browser agent sees what happened with `browser.snapshot`.
6. **Stored arguments, fields, targets and results are erased** when the outcome is delivered, on denial or expiry, or when an undelivered outcome's 24 hours end. The gateway role still has no DELETE, so this is an `UPDATE`.

## Alternatives

- **Keep the agent's repeat, and only fix the display.** The display fix alone stops the forgery. But a yes would still do nothing unless the model repeats the call exactly in time, which is the failure seen with small models.
- **Return the outcome to every identical call for 24 hours.** It shields the person from a model that re-checks in a loop, but a deliberate second send that day is answered "already done", and the person is never shown it.
- **Run on approval, and push the result to the agent.** sesh has no channel back into a finished execution or a closed chat turn. Returning the outcome on an identical call needs no new channel, and keeps scripts that already re-run working.
- **Re-derive the shown text when the page loads.** The page could then drift from what was asked, and a browser target can't be re-derived once the page has changed.
- **Strip invisible and direction characters, instead of marking them.** The person would then approve text different from what runs.

## Consequences

- **What the person approves is what runs,** in full, and it runs on their yes. Agents no longer need to retry. A retry gets the outcome once; after that, the same call is put in front of the person again.
- **The gateway now acts after the agent's execution has ended.** It does so only on the person's decision, and only after the same checks as `/call`. Scope and credentials are re-read at that moment. A request made before an owner change runs under the new owner's scope, or not at all.
- **Accepted limits:**
  - A model that keeps repeating a call after it has the outcome asks the person again each time. Nothing runs without their yes, and the per-agent request limits cap it.
  - The browser match is on site, label and kind. A form whose fields changed under an unchanged button still counts as the same target.
  - A short window remains between the target check and the click, as it does for a direct call.
- **Content stays longer than before.** The gateway's approvals table now holds the full arguments until the outcome is delivered, or for at most 24 hours after the run. That table was already gateway-only (ADR 0007), and nothing new reaches the audit log or the notification.
- **Unchanged:** the approval-before-effect ordering of the audit (issue #17's next item), which methods are gated, the approval page's listener, its secret and its limits.
- **Documents:** the architecture's approvals section changes; the diagram doesn't, because no component or connection changes.
