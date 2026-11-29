# Quickstart: Personal agents in the chat

1. **Make the Open WebUI accounts.** In Open WebUI, sign in as the admin (`WEBUI_ADMIN_EMAIL`) and add ana and ben under Admin, Users.
2. **Add and link the users:**
   ```
   sesh user add ana --email ana@example.org
   sesh user add ben --email ben@example.org
   ```
3. **Give each one an agent:**
   ```
   sesh agent add ana-bot --owner ana --connectors mail,docs,browser --runtime hermes
   sesh agent add ben-bot --owner ben --connectors search --runtime hermes
   sesh up
   ```
   `sesh up` finds each account, and shows each agent only to its owner.
4. **Check:**
   - `sesh user list` shows both accounts found;
   - `sesh doctor` passes `webui-links`;
   - ana sees `ana-bot` and `agent-main`, and ben sees `ben-bot` and `agent-main`.
5. **If someone can't see their agent,** run `sesh doctor`. It names the user and the fix: link them, create their account, or run `sesh up`.

Stack test: `make stack-test STACK_TESTS=agent_stack`.
