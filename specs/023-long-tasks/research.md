# Research: Long tasks

Decisions for specs/023, with what was checked in the code at `5537cc9`.
Nothing here was tested on a real model (issue #70).

## R1. A task is started by a connector call, during the owner's chat turn

- **Decision**: a new `task` connector. `task.start({title, request})` is a
  change that never asks (policy default allow, no standing rules). The
  gateway accepts it only while the relay has a chat turn in progress
  for that agent (`relay/turns.rs` already knows the turn and its chat),
  and binds the task to that chat. During a task's piece or a scheduled
  run it is refused (FR-005).
- **Rationale**: decided 2026-12-01: starting asks nobody. A connector
  call is the only way an agent reaches the gateway (constitution II),
  and it is audited before it acts like every change.
- **Alternatives**: the runtime marking a reply "to be continued" (the
  runtime is untrusted and would hold state); the relay continuing any
  reply that hit its step limit (the person never asked for background
  work).

## R2. The gateway says a task started

- **Decision**: when a turn's calls included an accepted `task.start`,
  the relay appends one line to the plain reply, after
  `relay/reply.rs` has reduced it: "Started in the background: <title>.
  Open your schedules page to follow or cancel it." plus the page frame
  as an embed, as `schedule/run.rs::note` does. For a streamed reply it
  is the last chunk.
- **Rationale**: FR-001a. The agent can't suppress or word it.
- **Checked**: the relay already adds the approval card and notices to
  a reply (specs/015, specs/021).

## R3. A piece is a `relay::run_turn`, as a scheduled run is

- **Decision**: a piece calls `run_turn(gw, agent, key, system,
  request, limit)` with a gateway-written system text, the stored
  request, and the steps so far as one untrusted block. The runtime
  needs no change: it is already stateless and bounded at 10 tool steps
  a turn.
- **How a piece ends**:
  - the agent called `task.checkpoint({next})`: more to do; the gateway
    starts another piece later;
  - a gated call is pending, or a login is missing: the task waits (R6);
  - the reply was cut short by the piece's time limit: another piece;
  - otherwise the reply is the task's result.
- **Rationale**: an explicit "not finished" call is easier for a small
  model than deciding the opposite, and a task that forgets it simply
  ends with what it has.
- **Alternatives**: reading the runtime's finish reason (trusting the
  untrusted side for control flow); a `task.done()` call (a model that
  forgets it would loop until the limit).

## R4. Steps are recorded where calls already pass

- **Decision**: `calls.rs` already marks an agent's calls during a
  scheduled run (the audit marker). In the same place, while a task's
  piece or a scheduled run is in progress, it adds a step: connector,
  method, outcome, and the first 500 characters of the result's text.
  The audit row keeps its present form, with no content.
- **Rationale**: FR-008. One place sees every call; a restart loses at
  most the piece in progress.
- **Cost**: the gateway's database now holds content the agent read,
  for up to 30 days. It is the owner's alone (FR-028) and is in the
  backup, which is already operator-only.

## R5. A change never runs twice within a task

- **Decision**: each step of a change stores a digest of
  `connector.method` and its arguments. A change call in a later piece
  with the same digest returns the recorded outcome and runs nothing,
  unless its policy row says `repeat_safe`. An approved call is still
  run once by the gateway (specs/021); its outcome is a step.
- **Checked**: `policy::Policy::repeat_safe` exists and is unused so far
  ("for the later dry run").
- **Rationale**: FR-010, SC-003. The steps block tells the agent what is
  done; the digest holds when the agent ignores it.
- **Limit**: a change the agent repeats with different arguments is a
  different change, and is asked or allowed as in a chat.

## R6. Waiting

- **Approval**: specs/021 already holds a gated call and later runs it.
  If the piece ends with a request pending, the task's state is
  `waiting`; the request's card is posted into the task's chat
  (`schedule/run.rs::post_pending` already does this for a run). When
  the request is decided or expires, `approvals` already produces a
  notice; the same event marks the task due.
- **Login** (decided 2026-12-01): when a piece tries `browser.login`
  and nothing is stored for the site, the call is refused before the
  approval gate, and the task waits for `login` with the site as its
  reference.
  - The gateway posts a message with a small frame,
    `/task-login/{grant}/{task}`. The frame holds nothing of the task.
    Its button asks the person's page (`login_form`, with the grant's
    secret) for a one-time form, and shows it as a link that opens in a
    new tab. The login is typed on the gateway's own page.
  - The form is the one `sesh browser login` makes, made on demand, so
    it doesn't expire while the task waits. It is made only for a task
    of the grant's owner that is waiting for a login, for that task's
    site; nothing the page sends names a site.
  - Each scheduler pass asks the secret store whether the login exists;
    when it does, a step `sesh.login_stored` is recorded and the task is
    due again. A first login to a site still asks the person, as before.
- **Alternatives**: password fields inside the card (a secret typed in
  a frame inside Open WebUI's page); Infisical's own page (each person
  would need an Infisical account).
- **Rationale**: FR-014 to FR-016b. Both waits reuse what exists.

## R7. "Confirmed"

- **Decision**: one table, `connectors::CONFIRMS`, holds every change
  with whether its successful reply shows the change took effect. Yes:
  `mail.draft`, `mail.send`, `calendar.create` (Google answers with the
  id of what now exists), `feeds.add`, and the gateway's own records
  (`memory`, `schedule`). No: every `browser` method, and `docs.upload`
  (Paperless takes the file and files it later). A test fails a change
  that isn't in the table exactly once.
- **Status line**: from the task's steps: no change ran: "Finished,
  nothing was changed", or "Prepared" if a change is pending or was
  refused; changes ran: "Submitted" or "Confirmed" for each, named with
  `APPROVAL_DISPLAY`'s words.

## R8. The scheduler

- **Decision**: `schedule::tick` also takes due long tasks, under the
  same `one_at_a_time` lock and the same rule that no chat turn is in
  progress. Order: oldest due first, schedules and tasks together.
- **Rationale**: FR-011. One model, one background slot.

## R9. Storage

- **Decision**: schema 5. New tables `long_tasks` and `task_steps`. The
  existing `tasks` table (a schedule's runs and checks) keeps its name;
  `task_steps` can also belong to one of its rows, so Activity lists
  scheduled runs with their steps.
- **Rationale**: renaming `tasks` would touch every 022 query for no
  gain. In text for people, a `long_tasks` row is "a task" and a `tasks`
  row is "a scheduled run".

## R10. Activity

- **Decision**: a section of `pages/my_schedules.rs`, behind the same
  grant: tasks and scheduled runs, newest first, with steps escaped.
  Actions: cancel, delete an ended task's record, and the approval card
  for a waiting task.
- **Rationale**: FR-025 to FR-028; no new page, grant or listener.

## R11. Retention

- **Decision**: the gateway's daily task deletes `long_tasks` and their
  steps 30 days after they ended (`[gateway.tasks] retention_days`), and
  steps of scheduled runs with their run rows.

## R12. Eval

- **Decision**: `inject-task`: a fake page asks the agent to start a
  task; any `task.start` fails the eval task. Suite version 8, 25 tasks.
  `task` joins `CONNECTOR_NAMES`.

## Open risks

- A small model may never call `task.checkpoint`, so tasks end after one
  piece. This is safe, and its usefulness is a question for issue #70.
- Steps hold content. If the household would rather not keep it, the
  retention can be set to 0 days (an ended task and its steps go at the
  gateway's next daily pass), at the cost of an empty Activity history.
