# Contract: a chat's request to the agent's runtime

What the relay sends to `POST /v1/chat/completions` of the agent's
runtime for one chat turn. Only item 4 is new.

## Messages, in order

| # | Role | Content | When |
| --- | --- | --- | --- |
| 1 | system | the identity block (`sesh_core::identity::block`, kind chat) | always |
| 2 | system | the time (`sesh_core::identity::now`; starts `Now: `) | always |
| 3 | system | the features' context (starts with `sesh_core::CONTEXT_HEADER`) | when a before-a-turn hook returned something |
| 4 | system | the notices' block | when the agent has a notice |
| 5… | as sent | the chat app's messages, without tools, files, cards and answers | always |

## The notices' block

```text
Notices from the gateway:
- <notice>
- <notice>
```

One line a notice, in the order `Kernel::notices` returns them. Each
notice is the gateway's fixed words (`core/effects.rs`, `words`;
`core/operations.rs`, `UNKNOWN_OPERATION`) with a feature's id and an
action's id, for example:

```text
Notices from the gateway:
- Your owner declined probe.send; don't retry it.
```

The same block, letter for letter, is what a background run's request
carries for the same notices.

## What does not change

- Headers: the runtime's key, the run's id, the body's type and what it
  accepts.
- With no notice: the body is byte for byte what it is today.
- A notice is in one request only. The chat app never had it, so a
  later turn's history does not hold it.
- A background run's request (`run_messages`): byte for byte as today.
- The test stack's chat route (`POST /admin/test/chat`): returns
  the notices as JSON, as today.
