# 0109. One turn: a chat, a background run and the test stack's chat are put together in one place

- **Status**: Proposed
- **Date**: 2026-12-23
- **Feature**: specs/114-one-turn-module
- **Supersedes / Amends**: amends ADR 0043 (decision 7: a run is the
  one unit of agent work; the relay and the scheduler are peers that
  each start runs, and now neither does a turn's steps itself), ADR
  0086 (decision 1: where a reply's addresses are checked), ADR 0089
  (decision 12: a test stack hands its harness a background run; now a
  chat too)

## Context

A turn is one request to an agent, from what the gateway tells it
first to the end of its run. On main it was put together three times:
by the chat relay, by the scheduler for a background run, and by the
test stack's chat route with the eval's harness. Each built the
gateway's opening lines, asked the runtime, cleaned the reply, checked
its links, ran the features' after-turn hooks and ended the run, in
its own code.

They drifted. A chat's start took the agent's notices and marked them
told, and the relay never passed them on, so for weeks no agent heard
in a chat that an ask was declined (specs/111 fixed that alone). The
eval did not go through the relay, so no eval saw it. Smaller drifts
of the same kind: a streamed chat reply's links were checked by one
piece of code and a whole reply's or a background run's by another;
what a runtime's reply had dropped from it was audited in a chat and
not in a background run; the after-turn hooks ran for a background
run whose runtime failed and not for a chat's; a run's read addresses
were forgotten at four of its endings and kept at three.

An architecture review on 2026-12-23 named this its first finding. The
owner settled the shape with it, question by question.

## Decision

1. **One module owns a turn**: `core/runs/turn/`. It makes the opening
   lines, asks the agent's runtime, hands the reply back cleaned and
   checked, runs the after-steps, and ends a chat's run. A chat, a
   background run and the test stack's chat all go through it, and
   nothing else does any of those steps.
2. **One request.** What any turn's runtime is sent is one type with
   one writer of its body. The gateway's lines come first, the same
   for every turn and in one order: the identity block, the time, the
   features' context, a background run's fixed words, the notices.
   Notices are taken where the turn is put together, so they are told
   once to whichever turn of the agent comes first.
3. **The runtime seam has one method.** It answers with the reply
   already reduced to the allowlist (ADR 0025), as typed events. The
   reduction and the event splitter live in the seam; no other module
   reads a runtime's raw reply, and the seam imports nothing from the
   relay.
4. **A reply is a stream of checked pieces, always.** The turn checks
   every reply's addresses with the streaming check of ADR 0086. A
   chat passes the pieces on as they come. A reply nobody watches (one
   the chat app asked for whole, a background run's, the eval's) is
   read to its end and its answer kept. The whole-text path a
   background run's and a whole reply had is gone. Nothing a runtime
   sends after its reply's end marker is read.
5. **The after-steps run once for every turn that was put together**,
   before its run ends, whether or not the runtime answered. A chat
   whose runtime failed now has them run, as a background run's always
   did.
6. **What a reply had dropped from it, and a reply cut for its
   length, is audited for every turn**: by kind and count, never by
   content, with the run. The rows are the turn's (action `reply`),
   where they were the relay's (action `relay`) and a background run
   had none.
7. **Every run ends in one place**, `core/runs/ending.rs`: one run,
   the runs a restart or a break cut off, and a source's runs
   cancelled. What a run read is forgotten there, at every ending. A
   chat's turn that is dropped ends its run failed; a background
   run's is ended by the scheduler's recovery, which tells its source.
8. **The relay keeps what is the chat app's**: who may chat, the
   model list, answers to cards, what is taken out of the chat app's
   request, card frames and their refresh, the files event, the shape
   of what the chat app is sent. **The scheduler keeps what is a
   background run's**: what is due, the time limit, making way, a
   job's list, the end from the record, telling the source, posting.
9. **The test stack's chat is a turn.** Its route begins a chat's turn
   whose runtime is the harness (ADR 0089 d12's hand-over, for a chat
   by its run): the harness is handed the messages a runtime would be
   sent and gives back the reply, which is checked and ended as a
   chat's. The eval's harness uses what it is handed in place of lines
   of its own.
10. **Checks hold it.** `crates/sesh-cli/tests/principles.rs` fails
    when a second place builds the identity block, calls the before-
    or after-turn hooks, takes the notices, asks a runtime for a turn,
    ends a run's row, forgets a run's reads or reduces a reply.

## Choices left for the owner

Each follows from one turn and is not in his answers; any can be
turned back without undoing the rest.

- Decision 5 changes what happens after a failed chat (the hooks find
  nothing to show; the turn's egress row is written then, not with
  the next turn).
- Decision 6 adds audit rows to background runs and renames the
  action of the chat's.
- News taken for a turn whose runtime then fails is still lost, as on
  main for both kinds. Putting it back changes when a thing counts as
  told; it is now one change in one place, for its own spec.
- The eval tells each chat one fixed time. The harness goes on saying
  it, in place of the gateway's line with the time; the test route
  takes no time.

## Alternatives considered

- **Share helpers, keep three callers.** A function for the opening
  lines, another for the checks. Rejected: the notices were lost with
  the helper already there (`Started::notices`); what was missing was
  the call. One owner of the order of steps is the fix.
- **A turn that runs itself and pushes pieces to a sink.** The
  relay's card timer and the scheduler's time limit would then live
  inside it, or need a second channel to stop it. Rejected for a turn
  its caller pulls from and closes.
- **Keep the whole-text link check for replies that are kept.** One
  pass, no streaming state. Rejected: two checks that must agree
  (the owner's answer: one way).
- **Let the turn decide a background run's end.** Rejected: the
  job's list, a login it waits on and its time limit are a background
  run's rules, which the owner left with the scheduler. The turn
  carries the ending out.

## Consequences

- A gap in what a real chat's agent is told is a gap in the eval and
  in the turn's own tests.
- The relay and the scheduler are smaller; the turn is new. A change
  to how a turn works is made and tested in one place.
- The runs group (one agent slot, one scheduler loop) and the
  features group (job and schedule out of the core by name) each
  touch what is around the turn, not the turn.
- Two operator-visible differences: the audit rows of decision 6, and
  the test stack's chat routes' bodies (no compatibility kept, ADR
  0043 d30).
