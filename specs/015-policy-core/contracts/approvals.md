# Contract: the approval page's choices, and the chat card

## The approval page (extends specs/012)

**While pending,** the page offers:

```
[Approve once] [Deny]
Always allow: ( ) send mail to rypit@gmail.com            <- narrowest, preselected
              ( ) send mail to anyone @gmail.com
              [x] only ana-bot   ( ) all my agents
              Until: (•) I revoke it  ( ) 30 days
[Always allow]  [Always deny]
```

- **When the standing choices appear:** for a `standing` row. The page is always the agent's owner's (agents are personal, #25).
- **Widenings:** the choices are the row's widenings of the call's own scope: an address to its `@domain`, a host to `*.host`.
- **The POST body:** `{secret, decision: "approve" | "deny" | "always_allow" | "always_deny", scope?, agents?, expires?}`.
- **The gateway's checks:**
  1. it recomputes the call's scope;
  2. it checks the chosen scope covers the call and widens only declared fields;
  3. it saves the rule;
  4. it then approves or denies the request (012's compare-and-set).

  If the rule can't be saved, nothing is decided.
- **The reply:** as 012's, plus `"rule": {id, summary}`.

## The chat card

- **Delivery:** for each request asked during a chat reply, the relay adds `{"event": {"type": "embeds", "data": {"embeds": ["<base>/card/<grant>#<secret>"]}}}`.
- **`GET /card/{grant}`:** a shell, framed in the chat, with a strict CSP. It shows nothing until its script proves the grant's secret.
- **`POST /card/{grant}`:** `{secret, decision, …}` as above, with the grant's secret in place of the request's. It decides the same request through the same code.
- **`POST /card/{grant}/state`** with `{secret}`: the request's state and its page's HTML, which the card polls. Without the grant's secret it answers 403.
- **Expiry:** a grant expires with the live view's TTL. An expired grant shows "This card expired. The request is still on your phone."
