# Quickstart: Agents that know who they are and who they help

1. `make images IMAGES="stub gateway executor runtime"` and
   `STUB_SCRIPT=agent sesh up`, with a user linked to their Open WebUI
   account and an agent added with only an id, an owner, the `memory`
   connector and a runtime.
2. In Open WebUI, as the owner: the agent is listed as `sesh`. Send
   `[agent:whoami]`. The reply names sesh and the owner.
3. Send `[agent:remember] I'm vegetarian and we live in Tromsø`. Under
   the reply, the gateway's note says "sesh saved 2 memories".
4. Open "See what I remember" from the note. Both facts are listed, in
   the profile. Take one out of the profile; delete the other.
5. `sesh memory list <owner>` shows the same, with the profile column
   and the agent's id.
6. `sesh agent set <id> --display-name max --persona "Dry humour."`,
   `sesh user set <owner> --home Bergen`, then `sesh up`. The chat app
   lists max; `[agent:whoami]` answers as max. `sesh audit --agent
   <id>` still finds every earlier row.
7. `sesh memory link <owner>` prints an address that opens the page
   without a note.
8. As a second user, check that the first user's agent, note and page
   are out of reach.

Automated: `make check`, then `make stack-test
STACK_TESTS=agent_stack`, `STACK_TESTS=memory_stack` and
`STACK_TESTS=eval_stack`. The details are in
[contracts/](contracts/) and [data-model.md](data-model.md).
