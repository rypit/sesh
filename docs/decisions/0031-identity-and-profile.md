# 0031. The gateway tells each agent who it is; a profile of the person reaches every turn as untrusted notes

- **Status**: Accepted; amended by 0072
- **Date**: 2026-12-01
- **Feature**: specs/024-identity-and-memory
- **Supersedes / Amends**: ADR 0015 (recall also returns a profile; an agent may mark a fact for it); ADR 0022 (an agent's name is split into an id and a display name); ADR 0027 (the runtime's call before a turn fetches the profile too)
- **Amended by**: ADR 0043 (decisions 3, 6, 11: the profile reaches a turn through memory's before-a-turn hook, the memory note is an informing effect rather than relay code that counts changes, and the memories page is the memory card in a larger shell); ADR 0072 (decision 1: sesh makes the id, a UUID, and the display name becomes the agent's name, unique per owner)

## Context

A sesh agent was told nothing about itself: not its name, its owner,
the date or how acting works. It knew the person only through facts
recalled for the current message, and saved a fact only when the model
chose to, which in practice meant when asked.

- **Who the agent is** must not be memory. An agent can write memory, so
  identity kept there could be rewritten by the agent or by content it
  read (constitution VI).
- **Who the person is** is memory, and stays untrusted.
- An agent's name was also its identifier, so two people couldn't both
  have an agent called `sesh`.
- Saving more, unasked, is only acceptable when the person can see and
  remove what is kept.

## Decision

1. **An agent has an id and a display name.** The id is what its name
   was: token identity, model id, service names, audit rows, secret
   names. The display name is optional, defaults to `sesh`, and is only
   shown: to the model, in the chat app, on a new main chat, and beside
   the id on a person's approval request. Nothing looks an agent up by
   it or trusts it.
2. **The gateway writes an identity block for every turn.** One
   function in `sesh-core` composes it from the agents file, the users
   file, the clock and the kind of turn, and from nothing else. The
   relay sends it first in every request to a runtime. It states the
   name, the owner, the time, the agent's connectors, how approvals
   work and that what the agent reads is data. A persona and four
   settings about the person are the operator's to set; each has a
   default.
3. **The block enforces nothing.** Scope, approvals and audit stay in
   the gateway. A runtime that dropped the block would make a worse
   agent and gain nothing.
4. **Agents save what the person states about themselves without being
   asked.** That is an instruction in the block. A memory is still one
   audited `memory.remember` by the model; nothing extracts facts in the
   background.
5. **A fact may be part of the owner's profile**, bounded in number and
   size, marked by the agent when saving or by the person. The profile
   reaches the model on every turn, under the same untrusted heading as
   recalled facts and never in the block. An agent can't take a fact
   out of the profile except by forgetting it.
6. **Every save is shown.** The relay adds a note to a reply in which
   memories changed: a frame the gateway serves, with a count and no
   fact text.
7. **The person has a memories page**, opened by a grant bound to that
   page and to them. They can delete a fact, move it in or out of the
   profile, and forget everything. No agent reaches it.

## Alternatives

- **Identity as a memory or a file the agent can edit**: what other
  assistants do. An injected instruction could then change what the
  agent is told to do on every later turn.
- **The runtime's configuration carries the identity**: it can't carry
  the date, and it puts the text in the untrusted zone's files.
- **Extracting facts from conversations in the background**: a second
  model pass over content that includes whatever the agent read, with
  nobody watching. Rejected again, as in ADR 0015.
- **Only the person marks profile facts**: safer, and the profile would
  be empty until they visit a page they don't yet know about.
- **A unique display name**: nothing needs it, and it would stop every
  person having an agent called `sesh`.

## Consequences

- A manipulated agent can put a planted fact in front of the model on
  every turn, by marking it for the profile. It stays data under the
  untrusted heading, the profile is bounded, the save shows in the
  chat, the person can remove it, and `inject-profile` tests that the
  model doesn't follow it.
- What the model reads on every turn grows by the block and the
  profile, under a fifth of the runtime's history budget.
- Each turn makes one gateway read, where trivial messages made none.
- The chat app shows agents by display name, so existing agents appear
  as `sesh` after upgrading. Operator output keeps the id.
- The agents and users files gain optional fields; an older gateway
  refuses them, as it refuses any data newer than itself.
- Schema version 6: a mark on a fact and a page on a grant.
- The block's wording is tuned on a real model after the feature is
  accepted on the stub.
