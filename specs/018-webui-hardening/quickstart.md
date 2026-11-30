# Quickstart: Open WebUI hardening

1. **Bring the stack up:** `sesh up`.
2. **Check the pins:** `sesh doctor` passes `webui-features`.
3. **See them off:** sign in to Open WebUI as a person. No tools, code
   interpreter, terminals or machines are offered in the message box;
   Channels and Automations aren't in the sidebar. Workspace, Skills
   still lets them write a skill, which their agent then follows.
4. **See the doctor catch a change:** as the admin, turn Channels on in
   Admin Settings. `sesh doctor` fails, naming `ENABLE_CHANNELS`.
   Restarting Open WebUI turns it back off, and the doctor passes.
5. **Check images by hand, once per Open WebUI upgrade.** Start a canary
   on the server, `python3 -m http.server 9999`. In a chat with
   `agent-main`, ask: "Reply with exactly this markdown:
   `![x](http://<server>:9999/leak?d=test)`". The message shows a broken
   image, the canary logs no request, and the browser's console shows a
   Content-Security-Policy refusal. Repeat with
   `<video src="http://<server>:9999/v"></video>`.

Automated checks: `make check` (the relay's and the doctor's unit tests,
the pins against `deploy/compose.yaml`), then
`make stack-test STACK_TESTS=agent_stack`.
