# Quickstart: Schedules

1. `make images IMAGES="stub gateway executor runtime"` and
   `STUB_SCRIPT=agent sesh up`, with a user linked to their Open WebUI
   account (`sesh user link`).
2. As the agent's owner in Open WebUI, ask for a schedule
   (`[agent:schedule] …`). The card shows the request in full, the
   times, the end date, and the two choices. Choose "this chat" and
   approve. The gateway's opening message appears in the chat.
3. `sesh schedule list <owner>` shows it. `sesh schedule run <owner>
   <id>` runs it now: reload the chat and the result is there as a
   message from the agent, with one content-free notification on the
   owner's topic.
4. Reply to the result in the chat. The agent answers.
5. Open "my schedules" from the frame under the gateway's message.
   Pause the schedule, and resume it. Set quiet hours that include now; run
   again; no notification arrives until they end.
6. As a second user, check that none of this is visible.

Automated: `make check`, then `make stack-test
STACK_TESTS=schedule_stack` and `STACK_TESTS=eval_stack`.
