# 0029. The gateway owns schedules, starts their runs, and posts results into the person's chat

- **Status**: Accepted; amended by 0117
- **Date**: 2026-12-01
- **Feature**: specs/022-schedules
- **Supersedes / Amends**: ADR 0025 (Open WebUI's API keys are switched on, limited to its chat routes; its automations stay off); ADR 0014 (the `chat` network now carries calls both ways)
- **Amended by**: ADR 0043 (decision 7: a scheduled run is a run that the core's scheduler starts, records and posts; `schedule` is an ordinary feature with its tools, cards, commands and table); ADR 0112 (decision 6 is replaced: a schedule starts on a time only, and the gateway reads no page for it)

## Context

A sesh agent answers one chat turn and stops. People want standing
requests: "check this page every 4 hours and tell me if it changes"
(#62, #68).

- The runtime can schedule, and so can Open WebUI. Both are untrusted
  (constitution I): an injected instruction could set a recurring job
  the gateway could neither see, limit nor list.
- A schedule is standing authority, so it needs the person's yes on
  exactly what will run (constitutions V and VI).
- A run has nobody waiting for its reply. The household chose the chat
  as the one place its output goes, with no separate inbox.
- Nothing in sesh wrote into a chat before, except as the reply to the
  person's own message. Every chat route in Open WebUI acts as the
  signed-in person; there is no admin route into another person's chats,
  and sesh keeps admin chat access off (specs/022 research R1, tested
  against the pinned v0.13.5).

## Decision

1. **A `schedule` connector in the gateway.** `propose` always asks the
   person; no standing rule can allow it and none is offered. `list` is
   a read; `cancel` and `nothing` are changes that need no approval. The
   owner and agent come from the caller's token. A schedule's request
   text, trigger and agent never change after approval, and every
   schedule ends (90 days at most, extendable only by the person or the
   operator).
2. **Only the gateway starts runs.** A scheduler task in the gateway
   calls the agent's runtime itself, as the relay does, with a system
   message the gateway writes and the stored request. The gateway reads
   each runtime's API key for this, from its environment. One run at a time, and only when no
   chat turn is in progress. The runtime still schedules nothing, and
   Open WebUI's automations stay pinned off.
3. **The gateway posts results into the person's chat, acting as them.**
   - Open WebUI's API keys are switched on and limited to
     `/api/v1/chats`. `sesh up`, as Open WebUI's admin, issues a key for
     each linked person who owns an agent with a runtime, and keeps it
     in `secrets.env` like every secret sesh writes; the gateway alone
     reads it, from its environment.
   - One gateway module, `webui_chats.rs`, holds every call, over the
     existing `chat` network.
   - A result is posted as a plain reply, reduced by the relay's rules
     (ADR 0025). Approval cards and the gateway's own frames ride on a
     posted message as `embeds`, which don't reach the model.
4. **Approvals may carry choices.** A connector may declare choices for
   a method (here: where output goes, and whether the schedule may
   notify during quiet hours). Only the person sets them, on the page or
   the card; the gateway adds them to the stored call when it runs it.
   No argument an agent passes can set one.
5. **The person's page** is opened from a frame the gateway adds to its
   own posts, with a grant kept as a hash in the database. Quiet hours,
   the daily limit and whether results notify are set there, by the
   person only; the gateway applies them, and no connector method reads
   or changes them.
6. *(Replaced by ADR 0112: a schedule starts on a time only.)*
   **A watched page is read by the gateway**, through the agent's own
   browser (ADR 0013), so through the egress proxy. Only a digest of
   its text is kept, and an unchanged page starts no run.

## Alternatives

- **The runtime's or Open WebUI's own scheduler.** Untrusted, and
  invisible to the gateway.
- **Signing Open WebUI session tokens with its secret key.** That key
  signs in as anyone, the admin included, on every route.
- **Open WebUI's Automations made by the gateway.** Open WebUI would
  start runs, and a feature ADR 0025 pinned off comes back.
- **Writing to Open WebUI's database.** Each service owns its database
  (ADR 0010).
- **A separate inbox page for results.** Simpler, with no route into
  Open WebUI; the household chose one surface, the chat.
- **Passing the output's destination as an argument.** An agent would
  choose where the gateway posts.

## Consequences

- **The trusted zone is wider.** The gateway holds a key per person that
  can read, change and delete all of that person's chats, not only the
  ones it posts to. The household accepted this on 2026-12-01. The key
  is a secret like any other: never logged, never returned to an agent.
- **People can make an API key of their own** in Open WebUI. It reaches
  only their own chats. Open WebUI keeps one key per person, so a person
  replacing theirs stops the gateway's posts until `sesh up` issues a
  new one; `sesh doctor`'s `webui-chat-keys` reports it, and results
  wait meanwhile.
- **The gateway is a second module reaching Open WebUI** (principle
  VIII's map), and reads each runtime's API key. The architecture
  diagram gains the gateway's call to Open WebUI.
- **Calls during a run are attributed by agent.** If the owner chats
  with the same agent while its run is in progress, the audit can't tell
  which of the two a call belonged to; those rows say so.
- **An open chat doesn't refresh itself** when a result is posted; the
  notification's link opens it fresh, and the chat is marked unread.
- **A run's limit is its time.** The gateway stops waiting at
  `run_secs` and posts what arrived so far, marked as cut short. It
  can't count an untrusted runtime's steps, so the runtime's own step
  limit is a courtesy, not a control.
- **The gateway's own messages are told apart by their first line**
  (`**sesh** · <schedule>`), and a result by its schedule's name. Both
  are posted as the agent's entry, so a reply in the chat goes to the
  agent. A manipulated agent could imitate the first line in a result;
  it gains nothing by it: the gateway acts on nothing a chat says, and
  approvals are only ever cards and pages the gateway serves.
- **Chat keys are not hidden from people.** Whether Open WebUI can hide
  its API-key settings was not looked into; a person replacing their key
  is handled, not prevented.
- **One new crate**, `jiff`, for local times of day across daylight
  saving.
- **Not tested on a real model.** The feature is accepted on the stub
  model and the eval's scripted conversations (issue #70 comes last).
