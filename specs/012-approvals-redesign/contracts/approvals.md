# Contract: approvals (replaces specs/004 contracts/approvals.md where they differ)

## To the agent

### A new gated call (`/call`, then the MCP `execute` result)

```json
{"status": "approval_pending",
 "approval": {"id": "…", "expires_in_secs": 900},
 "error": "mail.send needs the person's approval. They have been asked. If they approve, the gateway carries it out for you; you don't need to do anything. To see the outcome, run the same call once more with the same arguments: it returns the result and doesn't do it again. Running it after that asks the person again."}
```

### An identical call later

| Request state | What the script's call returns |
|---|---|
| pending, live | HTTP 202, error "mail.send is still waiting for the person's approval (request …)". No new notification. |
| running | HTTP 202, error "mail.send was approved and is running now (request …)". |
| done, outcome `done`, not yet delivered | HTTP 200, the call's own result, as a direct call returns it (for example `{"message_id": "…"}`). Delivered once; the request is then closed. |
| done, outcome `failed`, `refused` or `unknown`, not yet delivered | HTTP 409, error "mail.send was approved, but <outcome text> (request …). It wasn't done; making the call again asks the person again." Delivered once. |
| denied, within the TTL | HTTP 403, error "mail.send was denied (denied by the person)", as today. |
| delivered, expired, an undelivered outcome past 24 hours, or no request | A new request, as above: the person is asked again. |

Any changed argument makes a different call.

## To the person

### Notification (unchanged, ADR 0016)

The title is "Approve: <agent> wants to run <connector>.<method>". The message is "<agent> wants to run <connector>.<method>. Tap to review." Since specs/034 FR-015 the title's `<agent>` is the agent's display name and the message's is the display name with the id in brackets, "max (house)"; for an agent no longer in the agents file, the id ("Agent house wants to run …"). The view action opens `<base>/approve/<id>#<secret>`.

### `GET /approve/<id>`

An HTML page, `Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-<fresh>'`, `X-Frame-Options: DENY`. It contains, in this order:

1. **A heading** written by the gateway: "Approve: <agent> wants to <description>".
2. **A field list** (`<dl>`): for each stored field, the gateway's label, then the value in its own bordered box, in full. Control, bidirectional and invisible characters appear as `⟦U+XXXX⟧` markers. Non-ASCII characters in address fields are highlighted with their code point.
3. **The gateway's sentence:** "Approving carries this out now, once. It expires in N minutes."
4. **Approve and Deny buttons,** while the request is pending.
5. **After a decision:** the state, whether the outcome has reached the agent yet, and the outcome text, such as "Done: sent", "Refused: the agent no longer has the mail connector; nothing was sent", or "Unknown: the gateway restarted while it ran; check before trying again".

### `POST /approve/<id>`

The body is `{"secret": "…", "decision": "approve"|"deny"}`.

| Case | Answer |
|---|---|
| Approved, and it ran | `200 {"state": "done", "outcome": "done", "message": "Done: <the method's word, such as sent>."}` |
| Approved, but refused at run time or failed | `200 {"state": "done", "outcome": "refused" or "failed", "message": "…; nothing was done"}` |
| Denied | `200 {"state": "denied", "message": "Denied. It won't run."}` |
| Wrong secret | `403` |
| Already decided, or the other device won | `409 {"message": "Already <state>."}` |
| Expired | `410` |
| Store or audit unavailable before the run (the decision's audit entry is written first) | `503`. Nothing ran, and the request stays pending. |

Each answer is audited, as today. An agent token on this listener is refused, as today.
