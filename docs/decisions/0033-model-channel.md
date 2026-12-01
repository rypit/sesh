# 0033. The gateway reaches models through one channel that can't act

- **Status**: Accepted
- **Date**: 2026-12-01
- **Feature**: specs/026-model-channel
- **Supersedes / Amends**: ADR 0005 (the gateway is now a client of the alias router too); ADR 0011 (a new pair network, `gateway-model`)

## Context

sesh itself needs a model for jobs that are neither a person's chat nor
an agent's turn: reading a sent file (specs/028), and turning text into
vectors and ordering results for search (specs/027). Until now the
gateway had no route to a model: the router's clients were Open WebUI,
the eval and each agent runtime.

These jobs take hostile content (a file or page that says "ignore your
instructions"), and their output is stored or handed to an agent. So
the way the gateway reaches a model matters more than that it can.

## Decision

1. **One module, `model.rs`, is the gateway's only way to a model.** It
   calls the alias router with a key of the gateway's own
   (`GATEWAY_ROUTER_KEY`, a listed and rotatable secret), on a pair
   network of its own with the router (`gateway-model`).
2. **Aliases starting with `sesh-` are the gateway's.** There are
   three: `sesh-vision` (text and images), `sesh-embed` (vectors) and
   `sesh-rerank` (scores). The gateway's key reaches only these, and
   every client key only the others; the router enforces both.
   `sesh-vision` follows `agent-main`'s model unless the operator names
   another.
3. **A job is a purpose, and a purpose is code**: a name and version,
   fixed instructions, what content it takes, limits on content, reply
   and time, whether it is immediate or background, and its alias. No
   connector method, MCP tool or page runs the channel with a purpose
   or instructions of a caller's choosing.
4. **A call can't act.** It offers the model no tools. Only the reply's
   text, vectors or scores are used; a tool call in a reply runs
   nothing. Text comes back as a type that is data: nothing reads it as
   an instruction, a decision or configuration (constitution VI).
5. **A call is for one person**, carries only their content, and is
   recorded in the audit log without it: the purpose, the person, the
   sizes, the time and how it ended.
6. **Calls take turns.** One at a time by default; a background purpose
   waits while a chat turn is in progress, as scheduled runs do.
7. This feature ships three self-checks, one per kind of call, which
   `sesh doctor`'s `model-channel` runs with content of sesh's own.

## Alternatives

- **The gateway calls the inference server directly.** Skips the alias
  router, so the operator couldn't repoint or see these calls, and the
  gateway would hold the inference server's address and key.
- **Reuse a chat alias and key.** A key that reaches chat models could
  be used for open-ended conversations; the split by alias is what
  makes "this key is for sesh's own jobs" checkable at the router.
- **Purposes as configuration.** An operator or an agent could then
  change what a model is told to do with a person's content.

## Consequences

- The gateway is on one more network and holds one more secret.
- The architecture diagram gains an arrow from the gateway to the
  router.
- specs/027 and specs/028 add purposes by registering them; the rules
  above need no change.
- On a fresh install the channel works if the chat model can read
  images; if it can't, the operator names another model for
  `sesh-vision`.
