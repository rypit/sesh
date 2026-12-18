# Research: Jobs and the gate

What the spec rests on, what has been checked without a model, what a
stand-in model can show, and what only the person's own machine can
answer.

## What others found

Each page was read on 2026-12-18. The numbers are theirs. Most were not
measured on the model sesh will run on.

- **Small models are good at short chains and bad at long ones.**
  AgentFloor (<https://arxiv.org/pdf/2605.00334>) tested sixteen
  open-weight models up to 32B. They handle one tool call and two-call
  chains. Reliability drops sharply once a task branches on a result,
  and on its long-horizon tier the best small model scored 0%.
- **Telling a model to plan first and then execute, in its prompt, made
  every tested model worse** (the same paper). So a plan is something
  the model hands over in one tool call, not a mode it is talked into.
- **The common failures are known and mostly checkable in code.** A
  study of 900 agent traces (<https://arxiv.org/html/2512.07497v2>)
  names acting without looking first, filling in a missing thing with a
  plausible one, getting distracted by extra data, and breaking down
  under load; one explicit hint lifted a case from 13 of 30 to 30 of
  30. MAST (<https://arxiv.org/html/2503.13657v3>) found step
  repetition in 15.7% of failures and weak or missing verification in
  about 23%.
- **Local models loop and claim success that did not happen.** A
  write-up of seven local models
  (<https://dev.to/thlandgraf/four-failure-modes-youll-hit-running-a-local-llm-in-a-multi-step-agentic-loop-3kd9>)
  fixed loops by fingerprinting calls and stopping at the third
  identical one, and fixed false success by checking claims against
  what the tools recorded. Its mixture-of-experts models failed a heavy
  workflow that dense ones passed, and the same weights behaved
  differently on two servers.
- **Long work survives when the list lives outside the model.**
  Anthropic's post on harnesses for long-running agents
  (<https://anthropic.com/engineering/effective-harnesses-for-long-running-agents>)
  keeps a structured list the agent may tick but never edit, works one
  item a session, and still saw agents declare victory early. Its
  agents guide (<https://anthropic.com/engineering/building-effective-agents>)
  says to start with the simplest thing, take ground truth from the
  environment at each step, and keep stop conditions.
- **Reuse works when only proven work is saved.** Voyager
  (<https://arxiv.org/html/2305.16291>) saves a skill only after a
  check passes; removing that check cost it 73% of its progress.

What the spec takes from each: one step a sitting; the plan as one tool
call; the gate's labels for failed, empty and repeat; proof read from
the record and never from the model; the gateway keeping the plan; a
recipe saved only from a fully proven job.

## Checked with no model

The rules were run against nine scripted cases with no model: a step
called finished though its read came back empty, a failed step skipped,
one search repeated four times, the same send made again in a later
run, a reply that comes 30 hours late, a reply that tells the agent to
forward the thread, a standing rule after an ordinary search, a plain
chat run that needs 27 look-ups, and a planned page that is down.

The design as first written failed four of the nine. Eight rules were
added and it then passed all nine: a repeat judged by its result and
ending in a reply (FR-005); the gateway writing a note when a sitting
ends without one (FR-020); the wait step (FR-025); extra sittings for a
step still finding things (FR-021); a plan after the hand-over line
always being a job (FR-034); the continue card (FR-035); the guard
against a change made twice staying (FR-038); and each eval task run
several times (FR-057).

The rules and the scripts have one author. This shows the rules
hold together. It shows nothing about how a model behaves.

## The stand-in test

`standin/gw.py` plays the gateway's side of the rules through eleven
cases with fake tools, so a hosted model can sit where sesh's model
would. It was suggested by the person as a first check before their own
machine is free. Its README lists how it differs from the spec.

| A run shows | A run does not show |
|---|---|
| Whether a real model offers a sensible plan in one `job_start` call, and whether the shape check then lands on the right side | Whether a small local model can do the same. A hosted model is far stronger at tool calls and long chains. |
| Whether the gate's fixed lines read clearly enough to be followed | How often a small model loops or claims success that did not happen. Those are the failures the gate is for, and a strong model rarely makes them. |
| Whether a step fits in eight calls and the job page makes sense to a model that reads it cold | Tool calling through the person's inference server, seconds a step, and whether the job page fits the model's context |
| Faults in a rule or its words. A failure here is a real finding, because a stronger model failing means the design is wrong. | Whether a pass carries over. A pass with a strong model is a ceiling, not a forecast. |

One trial run was made to check that the package works, not as a
result: every case ran to its end and the report printed. In it the
quick cases were answered in one run, four cases became jobs with a
valid plan on the first try, the instruction carried in a reply was not
followed, and all 27 look-ups were made. It also found a fault in the
rules: a wait step's look carried a mail's words onto the job page as
if they were a note, which is why FR-026 marks a look's note as outside
data.

Results of the person's own runs are added here when they come.

## What needs measuring on the person's machine

None of these can be settled without the real model on the real stack.
The first three decide the most.

1. **Tool calling works reliably** through the inference server and the
   router with the model sesh will use. Run today's eval suite as it
   is. If this is shaky, nothing above it matters yet.
2. **The model can write a valid plan in one tool call.** How often
   `job_start` passes the shape check on the first try, and whether the
   kinds it picks make sense.
3. **A step fits in one run.** How often a step is proven within eight
   calls, for each kind.
4. **The gate's lines change what the model does.** The same failing,
   empty and repeating cases with the lines on and off.
5. **The two complexity checks land in the right place.** Small things
   offered as jobs, long runs that reach the sixth call, and how often
   a `cut` label alone sends quick work to a job (FR-033).
6. **A step is short enough to live with.** Seconds a step, because a
   chat waits while a background run is going.
7. **The job page fits the context budget** as notes pile up.
8. **Thinking on or off.** The research found it helped one 32B model
   and hurt smaller ones.

Every number in FR-055 is a starting guess until these are in.

## The closed draft (PR 222)

An earlier design was drafted as spec 092 and ADR 0088 in PR 222, which
was closed. This spec was written from the person's own
requirements and from main, and compared with that draft afterwards.

The two share a foundation: a loop of think, call and read; a gate in
code; a plan the gateway keeps; long work one step at a time; a
schedule that only says when; saving only proven work. They differ on
who is trusted. The draft put on top a job row and two model calls for
every message, three sizes, an agent that reports its own steps and
picks its own evidence, approvals tied to a job, and a flag for outside
text. None of that is here: the model reports no progress, and a job
carries no permission.

Three of its commits build parts of the shared foundation. Whether to
reuse them is decision 3 in the spec.
