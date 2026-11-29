# Quickstart: Policy core

## Prerequisites

- Dev images: `make images`.
- A stub stack with a user and an agent:
  - `sesh init --stub`
  - `sesh user add ana`
  - `sesh agent add ana-bot --connectors mail --owner ana`
  - `sesh up`

## 1. Always allow from the page

1. Ask ana-bot to send a mail to `rypit@gmail.com`. The request reaches ana's topic.
2. Open the link and choose **Always allow** (it's preselected for that address). The mail is sent.
3. Ask again: the mail is sent with no notification.
4. `sesh policy list ana` shows the rule.

## 2. Every recipient must match

Send to `rypit@gmail.com` with `copy@example.org` in Cc. It asks.

## 3. Revoke

`sesh policy revoke <id>`. The next mail to `rypit@gmail.com` asks.

## 4. The chat card

With the stub's agent chat (`STUB_SCRIPT=agent`), ask your own agent to do something gated in Open WebUI (multi-user support, #25, lets each person chat with their own). A card appears in the reply. Approve it there, and the card shows the outcome.

## 5. Tests

```
cargo test -p sesh-gateway policy
make stack-test STACK_TESTS=gateway_stack
make stack-test STACK_TESTS=agent_stack
```
