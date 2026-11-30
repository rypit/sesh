# Quickstart: Approvals that wait

1. `make images IMAGES="stub gateway executor runtime"` and
   `STUB_SCRIPT=agent sesh up`.
2. As the agent's owner in Open WebUI, ask the agent to do something
   gated (`[agent:send] …`). The card appears; approve it within a minute.
   The reply continues by itself and says it was sent.
3. Ask again, and wait more than a minute before approving on the phone.
   The reply says it's waiting. Ask the agent anything else: its reply
   starts by telling you the earlier send was approved and done.
4. Open the status link a URL-mode client was sent
   (`<approvals base>/status/<id>`): it shows the request's state and
   offers no way to decide.

Automated: `make check`, then `make stack-test STACK_TESTS=gateway_stack`
and `STACK_TESTS=eval_stack`.
