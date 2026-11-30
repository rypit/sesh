# Quickstart: Browser

The agent's browser is a Chromium container per agent, driven by the
gateway over CDP and online only through the gateway's egress proxy
(ADR 0013). The live window appears in the chat (ADR 0014).

```sh
scripts/dev-images.sh browser           # the browser image, once
sesh agent add household-agent --owner household \
  --connectors search,docs,browser --runtime <runtime>
sesh up
sesh doctor            # browsers: ok
```

Save a site login without the agent seeing it:

```sh
sesh browser login household bank.example
```

It prints a one-time link; the person fills in the login there. The agent
can use it only on that site, and the gateway fills it in.

In Open WebUI (http://127.0.0.1:3000), ask `household-agent`:

- "Read https://example.org/article and summarise it." (`browser.read`)
- "Log in to the bank and download this month's statement." → the first
  login on a site waits for approval; the download lands in Paperless
  with `docs.upload`, never in the model's context.
- Watch it work in the live window under the reply; take over, then hand
  back.

Home-network addresses, `file:`, `chrome:` and `javascript:` URLs are
refused.

In development, `make stack-test STACK_TESTS=browser_stack` runs the
test against the stub's fake sites.
