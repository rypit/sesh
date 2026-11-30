# Contract: the `execute` reply and elicitation

## The reply

As today (`status`, `result`, `error`, `logs`), behind the untrusted-data
header, plus:

```json
{
  "status": "completed",
  "result": "...",
  "approvals": [
    {"id": "a1b2", "call": "mail.send", "outcome": "done", "text": "sent", "result": {"id": "m42"}}
  ],
  "notices": [
    {"id": "c3d4", "call": "calendar.create", "outcome": "denied", "text": "denied by the person"}
  ]
}
```

- `outcome`: `done`, `refused`, `failed`, `unknown` (a run's), `denied`
  or `expired`. `result` only for `done`, and only while held.
- When any of this execution's requests is still undecided at the end of
  the wait: `status: "approval_pending"` and today's `approval` and
  `error`, for the first undecided one; `approvals` lists the decided
  ones.
- `notices` appears on any `execute` reply, before anything else the
  script did, when the agent has undelivered outcomes. Each is delivered
  once.

## Elicitation (to clients declaring `elicitation.url`)

During a wait, once per waiting request:

```json
{"method": "elicitation/create", "params": {"mode": "url",
  "message": "mail.send is waiting for ana's approval: decide on the card in your chat or on your phone",
  "url": "https://<approvals base>/status/a1b2", "elicitationId": "a1b2"}}
```

The answer (`accept`, `decline`, `cancel`) is ignored. When the request is
decided: `{"method": "notifications/elicitation/complete", "params":
{"elicitationId": "a1b2"}}`. Form mode is never sent.

## The status page

`GET /status/{id}` on the approvals listener: the call, the agent, its
state and where to decide. No form, no button, no script; 404 for an
unknown id.
