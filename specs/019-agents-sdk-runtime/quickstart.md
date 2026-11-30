# Quickstart: Agents SDK runtime

1. **Build the images:** `make images IMAGES="stub gateway executor runtime"`.
   The runtime's build runs its unit tests and refuses any optional SDK
   module.
2. **Add an agent with a runtime** (contracts/cli.md):
   ```
   sesh user add sam --email sam@example.org
   sesh agent add sam-agent --owner sam --connectors search,geo,mail,docs,feeds,memory --runtime agents-sdk
   STUB_SCRIPT=agent sesh up
   ```
   `sesh up` reports `agent sam-agent is up (agents-sdk, tools: the gateway's only)`.
3. **Check:** `sesh doctor` passes `agent-runtimes`, `network-layout` and
   `webui-features`.
4. **Chat:** as sam in Open WebUI, ask the agent's scripted steps
   (`[agent:search] …`, `[agent:weather] …`). Replies stream; the
   gateway's audit shows each call.
5. **Upgrade an older install:** on a stack whose `agents.toml` records an
   older runtime value, `sesh up` moves the agent, says so, and removes
   the old data volume after the backup.
6. **Nothing of the previous runtime is left:** `make check` passes its
   name guard.

Automated: `make check`, then `make stack-test STACK_TESTS=agent_stack`
(and `memory_stack`, `browser_stack`), one at a time.
