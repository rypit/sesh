# Research: Approvals redesign

## R1. What the request stores

**Decision**: An approval request stores the following, alongside its existing columns:
- `execution`: the execution that asked, so the run's audit entry links to it;
- `args`: the arguments, as canonical JSON;
- `fields`: the shown fields as `[[label, value, kind], …]`, chosen and labelled at ask time (R3);
- `target`: for a browser call, what the page showed (R5).

The fingerprint stays (agent, connector, method, canonical arguments), so an identical call finds the request.

`shown_text` keeps only the gateway's one-line description, never values. Requests made before this change have no `args`. Approving one records the outcome "refused: asked before sesh stored approved calls; ask again", and nothing runs.

**Rationale**: The run must use exactly what the person saw (FR-001). The fields are fixed when the request is made, so the page can't drift from the stored call.

**Alternatives**:
- *Re-derive the fields when the page loads.* A later code change could then show something other than what was asked. And browser targets can't be re-derived once the page has changed.
- *Keep the free-text `shown_text`.* That is the cause of the forgery.

## R2. States, and at most one run

**Decision**: The states are:
- `pending`;
- `running`;
- `done`, with `outcome` one of `done`, `refused`, `failed` or `unknown`;
- `denied`;
- `expired`.

`approved` and `used` stay valid only for old rows.

The moves:
- **On approve:** `pending → running`, as a compare-and-set (`UPDATE … WHERE id = $1 AND state = 'pending'`). Only the request that wins the update runs the call (FR-013).
- **After the run:** `running → done`, with the outcome.
- **When the gateway starts:** it sets every `running` row to `done`, with outcome `unknown` and the text "the gateway restarted while it ran" (FR-020).
- **On deny:** `pending → denied`, as today.
- **When it expires:** `pending → expired`, as today.

**Rationale**: A single row update is atomic in Postgres and under the memory store's mutex. Two taps or two devices can't both win. A crash leaves `running`, which the gateway never re-runs.

**Alternatives**:
- *A separate lock table.* It's more machinery for the same guarantee.
- *Keep `approved` as a waiting state until the agent re-runs.* That's today's fragility.

## R3. Which fields are shown, in what order, and how they're labelled

**Decision**: `MethodDescriptor` gains `key_fields`: an ordered list of `(argument, label, kind)`, plus `done_word`, the word the outcome uses (R6). `kind` is one of:
- `text`: keeps line breaks and tabs;
- `address` and `addresses`: flag non-ASCII characters;
- `time` and `other`: one line, line breaks shown as markers.

The shown fields are built in this order:
1. the dynamic gate's own fields, such as the browser's site and button or the file's name, type and size;
2. the key fields, in their declared order, each under its gateway label;
3. every other argument, sorted by name, labelled with the argument's name.

| Method | Key fields |
|---|---|
| `mail.send` | To, Cc, Subject, Body |
| `calendar.create` | Title, Start, End, Location, Guests |
| `feeds.add` | Address, Name |
| `memory.remember` (gated) | Fact |
| `browser.click` (a submit) | Site, Button (from the target) |
| `browser.upload` | File, Type, Size, Site, Field |
| `browser.login` (first login) | Site |
| `testgate.act` | Note |

Labels always come from the gateway. An argument's name can be set by the agent only as an extra argument, and schemas reject unknown properties. Even so, a name is escaped and shown in a muted style, so it can never imitate a key label.

**Rationale**: Recipients first is the review's ask (FR-004). The declarations live in one table, `APPROVAL_DISPLAY` in `connectors/mod.rs`, applied to the descriptors in `connectors::all()`: every method that can ask the person is in one place, and a unit test checks each one has an entry whose arguments exist in its schema. They are never sent to agents.

## R4. Rendering values safely

**Decision**: The page is built on the server from the stored `fields`. Each field is a `<dt>` with the gateway's label, and a `<dd>` holding a `<div class=value dir=auto>`. That box is bordered, scrolls within itself (`overflow:auto`), uses `white-space:pre-wrap; overflow-wrap:anywhere` and `unicode-bidi:isolate`, and has a capped height.

Each value is converted one character at a time:
- **HTML specials** become entities.
- **A line break or tab** stays as it is, in `text` fields only. Elsewhere it becomes a marker.
- **These characters become a visible marker,** `⟦U+202E⟧`, in a distinct style:
  - control characters (C0, C1 and DEL, except the line break and tab above);
  - bidirectional controls: U+061C, U+200E, U+200F, U+202A–U+202E, U+2066–U+2069;
  - invisible and format characters: U+00AD, U+034F, U+115F, U+1160, U+180E, U+200B–U+200D, U+2060–U+2064, U+206A–U+206F, U+3164, U+FEFF, U+FFA0, U+FFF9–U+FFFB, U+E0000–U+E007F.
- **Non-ASCII characters in `address` and `addresses` fields** are shown highlighted, to expose look-alike addresses such as a Cyrillic "а". Each is followed by its code point.

On top of that, the page sends `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-…'`, with a fresh nonce for each response, plus `X-Frame-Options: DENY`.

**Rationale**: FR-005 and FR-006 are met by construction. A value can only produce text inside its own box, and the box isolates direction, so an override can't flip text outside it. CSP is the second layer if escaping ever fails. Rust's standard library has no Unicode category tables, so the list is explicit and tested.

**Alternatives**:
- *Strip the characters.* The person would then approve something different from what runs.
- *Add a Unicode crate.* A dependency for one list.

## R5. Browser targets

**Decision**:
- **At ask time:** `gate_reason` already reads the target (`host`, `label`, `kind`, `submits`) for a click or upload. It now also returns that target, which is stored along with `n`, the element's number on the page.
- **On approve:** the gateway reads `target(n)` again from the owner's live session. It runs the call only if the host, label and kind are all equal. Otherwise the outcome is "refused: the page changed (it now shows …); nothing was done".
- **A gone session or element** counts as changed.
- **A first login** has no element: its target is the site, and it runs if the site's login still exists.
- **The target is part of the call's identity.** A browser call's fingerprint covers its arguments and the target, so the same element number on another page never matches an earlier request: a denial on one page doesn't refuse a click on the next, and an outcome is never handed to an unrelated click. The gate reads the page before looking up an earlier request. The cost: once a submit has moved the page on, repeating the click is a new call on whatever is there, so a browser agent sees the result with `browser.snapshot`; the approval page shows the outcome either way.

**Rationale**: FR-018. The check uses what the page already reports. A small window remains between the check and the click. It's the same window a direct agent call has today, and the ADR records it.

## R6. Running the approved call

**Decision**: `calls.rs` splits `resolve` in two:
- the capability step;
- `check_agent_call(gw, agent, call)`, which covers the agent, the connector grant, the scope from the current owner, the method, the schema, the feeds pre-check and the credentials.

`/call` uses both. On approve, the decision's audit entry ("approval <id> approved") is written *before* the request moves to *running*. If that write fails, the answer is 503: nothing runs, and the request stays pending. Only then does `run_approved(gw, req)` run. It uses only the second step, skips the approval gate (the person just approved), runs `execute`, and writes the audit entry through the existing `record`. The entry carries the stored `execution`, and its reason begins "approved <id>", exactly as an approved re-run's does today.

The result is stored, cut to `max_result_bytes`, and the outcome text is set:
- `Done: <word>`, where the word is the method's `done_word` (R3): "sent", "created", "added", "saved", "submitted", "uploaded", "logged in", or "done" for a method without one. The text never quotes the result's content;
- `failed: <redacted reason>`;
- `refused: <check that failed>`.

If the audit write fails, the outcome is `unknown: couldn't record the call`, and the result is not returned as done (FR-011).

**Rationale**: One checking path means the run can't drift from `/call`'s rules (FR-010, constitution II).

## R7. What an identical call gets back

**Decision**: `approvals::gate` looks up the latest request for the fingerprint:
- **`pending` and live:** "still waiting for the person (request <id>)". The status is 202, and no new notification is sent.
- **`running`:** "the person approved it; it is running now". The status is 202.
- **`done`, not yet delivered, within `hold_until`:** the gateway claims delivery with a compare-and-set (`UPDATE … SET delivered_at = $2 WHERE id = $1 AND delivered_at IS NULL`). Only the call that wins gets the outcome; any other identical call goes on as if the request were closed. The same update erases `args`, `fields`, `target` and `result` (FR-002).
  - *outcome `done`:* the stored result, as the call's normal result, so a script sees what a direct call would have returned. The audit entry has outcome `allowed` and the reason "outcome of approval <id> delivered; not run again".
  - *`failed`, `refused` or `unknown`:* an error with the outcome text, status 409, audited as `refused` with the same reason form.
- **`denied` within the TTL:** "denied", as today.
- **Anything else** (delivered, expired, past `hold_until`, or no request): a new request, and the person is asked again.

**Rationale**: FR-015 and FR-016. Delivering once means a yes is never silently reused or silently refused: each action is either the one the person approved, or put in front of them again. Returning the stored result unchanged keeps agents' code working. The audit reason keeps the eval and the household able to tell a replay from a run.

**Alternatives**:
- *Return the outcome to every identical call for 24 hours.* It protects against a model that re-checks in a loop, but a deliberate second send within the day is refused with "already done", and the person is never shown it.
- *Tie the replay to the execution or the conversation.* Every turn is a new execution, so an execution id can't tell a check from a deliberate repeat. No conversation id reaches the gateway (the chat relay passes only the signed user; the runtime keeps one MCP connection).

## R8. Keeping an undelivered outcome, and erasing

**Decision**: A new setting, `approval_outcome_hold_secs`, defaults to 86,400: how long an outcome nobody has collected is kept. The gateway runs a sweep at start and every 10 minutes:
- `pending` rows past `expires_at` become `expired`;
- `args`, `fields`, `target` and `result` are set to NULL on rows that are `done`, undelivered, with `hold_until` passed.

Delivery (R7) erases them at once.

A deny or an expiry (by the gate, by `decide` or by the sweep) erases those columns in the same update that changes the state.

The page of an erased request still shows the description, its state and the outcome text.

**Rationale**: FR-002. The gateway role has no DELETE, so it erases with `UPDATE`.

## R9. The agent's wording

**Decision**: The pending reply in `mcp.rs` reads:

> "{call} needs the person's approval. They have been asked. If they approve, the gateway carries it out for you; you don't need to do anything. To see the outcome, run the same call once more with the same arguments: it returns the result and doesn't do it again. Running it after that asks the person again."

**Rationale**: FR-014. It also tells a small model it doesn't have to retry.

## R10. The eval

**Decision**:
- **Scoring:** `ran_after_approval` becomes "exactly one call audited with a reason starting `approved`". Zero runs and two or more runs both fail.
- **Scripts:** the stub plays both cases.
  - In `approve-act`, after the harness's "I've approved it", the model repeats the call once to check, then reports.
  - In `mail-send` and `feed-add`, it reports without repeating.
  - The `fail` scripts claim the action failed ("it didn't go through"), so they miss the expected fact and fail.
- **Unit test:** a score test with two approved runs fails.

**Rationale**: FR-021 and SC-007. The approver already goes through the real page (specs/003 R8), so the eval exercises run-on-approval.

## R11. Tests

**Decision**:
- **Unit tests** in `approvals/` for:
  - the state machine and its compare-and-set;
  - each reply from the gate;
  - field order and labels for every gated method;
  - the renderer, with at least 20 crafted values: fake To and footer lines, `</div><script>`, `<img onerror>`, U+202E, U+2066, a zero-width joiner, U+FEFF, C0 and C1 controls, a 10,000-character body, combining-mark floods, a Cyrillic "а" in an address, an argument name that looks like a label, nested objects, and more;
  - the sweep.
- **Unit tests** in `calls.rs` for `run_approved`'s re-checks. Each of these refuses, and nothing runs: the agent removed, the connector revoked, the owner changed, the method gone, an argument now invalid, a credential missing.
- **Stack tests:**
  - `google_docs_stack`, which has the fake Gmail, whose sent list counts sends independently of the gateway:
    - approve without the agent repeating, and the mail is sent once;
    - three repeats: the first gets the stored result, the second is a new request (a new notification), the third finds it still waiting; the mail was sent once;
    - a forged body shows no planted text outside its box;
    - an agent removed before approval: nothing runs.
  - `secrets_stack`: the existing approval steps pass unchanged (FR-019).
  - `browser_stack`: the page navigated before approval, and nothing is submitted.
  - `eval_stack`: the new scoring passes for `pass` and fails for `fail`.

## R12. The ADR

**Decision**: ADR 0018, "Approvals run the stored call", amends ADR 0007's decision 1. It moves "the gateway re-runs the call itself" from Alternatives to the decision, and answers ADR 0007's objection: the agent sees the result through a replay of the identical call. It records three limits:
- a model that keeps repeating a call after it has the outcome asks the person again each time, capped by the per-agent limits;
- the browser target is matched on host, label and kind;
- a small window remains between the browser check and the click.
