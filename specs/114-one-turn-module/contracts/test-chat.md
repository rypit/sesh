# Contract: the test stack's chat

On the admin listener, with the admin token, on a test stack only
(`Settings::test_stack` and a hand-over); 404 anywhere else, as if the
routes were not there. An agent's token is refused and audited
against it, as on every admin route.

## `POST /admin/test/chat`

Request: `{"agent": <id>, "message": <the person's message, may be empty>}`.

Starts a temporary chat's run for the agent (409 while its background
run is in progress, as the relay's start), audited as the operator's
("a test stack's chat started", with the run), and begins a chat's
turn for the one message. Answers when the turn's request waits for
the harness:

```json
{"run": 1234,
 "messages": [
   {"role": "system", "content": "<identity block>"},
   {"role": "system", "content": "Now: …"},
   {"role": "system", "content": "Context for this turn …"},
   {"role": "system", "content": "Notices from the gateway:\n- …"},
   {"role": "user", "content": "<message>"}],
 "tools": null}
```

`messages` is what the agent's runtime would be sent
([request.md](request.md)); a system message is there only when it
has something to say.

503 if the audit row cannot be written or the turn cannot begin; the
run is ended failed.

## `POST /admin/test/chat/end`

Request: `{"agent": <id>, "run": <run>, "reply": <the reply's text, may be empty>}`.

Gives the turn its reply, as the runtime's. The turn checks it, runs
the after-steps and ends. Answers:

```json
{"end": "finished", "shown": [{"kind": "show", "feature": "…", "key": "…"}], "reply": "<the reply as checked>"}
```

`end` is the run's ending (`finished`, `waiting`, `failed`); `shown`
is every delivery of the run (a card's feature and key, never an
address). 410 when the run is not a chat waiting for its reply here.

## What changed

- `/admin/test/chat` answered `{run, context, notices}`; it answers
  `{run, messages, tools}`.
- `/admin/test/chat/end` took `{agent, run}`; it takes `reply` too and
  answers it checked.
- No compatibility with the old shapes (ADR 0043 d30): the eval's
  harness changes with the gateway.
