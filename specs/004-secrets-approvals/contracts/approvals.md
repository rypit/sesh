# Contract: approvals

> Since specs/012 (ADR 0018), the agent's replies, the approval page and its answers follow [specs/012's contract](../../012-approvals-redesign/contracts/approvals.md) where the two differ: the gateway runs the stored call on approval, and an identical call collects its outcome once.

## To the agent (MCP `execute` result)

```json
{"status": "approval_pending",
 "approval": {"id": "…", "expires_at": "…"},
 "error": "testgate.act needs the person's approval. They have been asked. Once they approve, run the same call again with the same arguments."}
```

A re-run after a decision returns either the call's normal result
(approved), or `error` = "testgate.act was denied" or "the approval
expired".

## To the person (ntfy)

Content-free (ADR 0016): the notification names the agent and the
method; the values are only on the approval page.

`POST http://ntfy/<topic>` as `sesh-gateway`, with this JSON:

```json
{"topic": "<topic>",
 "title": "Approve: <agent> wants to run <connector>.<method>",
 "message": "Agent <agent> wants to run <connector>.<method>. Tap to review.",
 "priority": 4,
 "actions": [{"action": "view", "label": "Review", "url": "<base>/approve/<id>#<secret>", "clear": true}]}
```

## Approval page (`:7002`)

- **`GET /approve/<id>`:** an HTML page showing the request's
  `shown_text` and expiry, with Approve and Deny buttons. The page reads
  the secret from the URL fragment. The page itself holds no secret.
- **`POST /approve/<id>`,** body `{"secret": "…", "decision":
  "approve"|"deny"}`:
  - `200 {"state": …}` when decided;
  - `403` for a wrong secret;
  - `409` when already decided;
  - `410` when expired.

  Each answer is audited.
- **Refused here:** any `Authorization: Bearer` header carrying an agent
  token. The answer is 403, and the attempt is audited.
