# 0038. An approval is a question and a summary in the gateway's words, with the whole call one tap away

- **Status**: Accepted
- **Date**: 2026-12-03
- **Feature**: specs/032-approval-summaries
- **Supersedes / Amends**: ADR 0018 (what the approval page shows: the field-by-field view stays, and moves under the summary); ADR 0028 (a reply that waits for approval is no error)
- **Amended by**: ADR 0043 (decision 10: an action's question and button words come from its feature's declaration, not the `WORDS` table, and stay fixed text by type)

## Context

The approval page and the card in the chat showed every field of a
call in a bordered box, under the heading "Approve this action?". It
was complete, and it read like a form of settings: values that can't be
changed looked like inputs, an argument and the gateway's own reading
of it both appeared ("Runs: every 4 hours" beside `trigger:
{"every_minutes": 240}`), and the agent's id sat in a box of its own.
A person had to work out what was being proposed.

The view exists so a person can decide. It must stay honest: nothing
an agent writes may pass for the gateway's words, and nothing may be
hidden.

## Decision

1. **A question per action, written by the gateway.** `approvals::render::WORDS`
   holds, for each action that can ask, its question and the words on
   its two buttons ("Send this email?", "Send", "Don't send"). They are
   fixed text; no argument's value is ever part of them. A test fails
   when an action in `APPROVAL_DISPLAY` has no words, or words name an
   action that is gone.
2. **A summary of real values.** Under the question: the fields the
   gateway labels, as plain lines; each long text as a quotation, whole,
   escaped and with hidden characters marked as before. Above the
   question the view says "Approval Required"; the agent is named in
   the details, and in the chat by the chat's own heading.
3. **Only choices are controls.** What the person may choose
   (`Asked::choices`) is the only thing drawn as a control. Standing
   rules, where an action offers them, sit under "Always allow or
   deny requests like this". A schedule's name, rhythm and end read as
   one line; the name is the agent's text, so it alone is bold.
4. **The whole call stays.** "Exactly what will be done" holds the
   stored request's line (display name and id, the call's name) and
   every field as it was shown before. After a decision it reads "was
   done" or "was asked".
5. **What needs a second look opens itself.** When a value holds a
   marked hidden or look-alike character, or the call has an argument
   the summary has no place for, a notice says so above the buttons and
   the details are open.
6. **An argument the gateway restates isn't "unplaced".** A gate that
   reads a call says which arguments its own fields or choices already
   say (`Asked::restated`; a schedule's `trigger`, `ends` and `loud`).
   Such an argument is still listed in the details, by its name. It is
   stored as a fifth element of a field's row; a request stored before
   this has none, and is treated as not restated, so it gets the notice.
7. **Waiting for the person is not an error.** An `execute` reply
   whose gated call is still waiting was marked as a failed tool call,
   with its text under `error`; a runtime showed the agent "Error: …",
   and an agent could repeat that to the person. It is now an ordinary
   reply: `status` stays `approval_pending`, and what happens next is
   under `waiting`. Approvals being unavailable is still an error.
   (Amends ADR 0028.)
8. **A stored request carries no test tag.** The stub model's scripts
   stored requests tagged for its own use (`[agent:quiet] …`), and the
   person read the tag on the approval. The stub now knows its stored
   requests by their words.

## Consequences

- No rule about what asks, what a choice may be, or what approving
  does changes. The stored request is unchanged apart from the mark in
  item 6; there is no schema change.
- The page and the card are still one function (`approval_body`).
- A connector's author who adds a gate must add its words, or the test
  fails; an argument they neither label nor mark restated shows the
  notice on every request, which is the safe way to be wrong.
- A summary can be read faster than the full view, so a person may
  read less. Item 5 is the guard: what the summary can't show plainly
  is never left closed.
- The agent's id is no longer in the heading; it is in the details.

## Alternatives considered

- **A sentence written from the values** ("Send an email to kim about
  lunch"). Refused: a value inside the gateway's sentence can read as
  the gateway's words.
- **Letting the agent supply the summary.** Refused outright
  (constitution VI): the summary would be the agent's claim about its
  own call.
- **Dropping the full view.** Refused: the summary is only safe to
  trust while the whole is there to check.
