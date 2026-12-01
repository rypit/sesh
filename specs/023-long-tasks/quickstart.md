# Quickstart: checking long tasks by hand (stub mode)

1. `sesh init --stub`, add a user and an agent with `--runtime
   agents-sdk --connectors search,task,testgate`, link the user,
   `STUB_SCRIPT=agent sesh up`.
2. In the chat: `[agent:task] compare the crossings`. The reply ends
   with the gateway's "Started in the background" line.
3. Within a minute the result is in the chat, after three pieces, with
   "Finished, nothing was changed".
4. `[agent:task-gated] book it`: the chat gets a card; `sesh task list
   <owner>` says `waiting (approval)`. Approve: the result says
   "Submitted".
5. Open the schedules page from the frame: Activity lists both, with
   steps. Cancel a running one.
6. `make stack-test STACK_TESTS=task_stack`.
