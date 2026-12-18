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

`standin/gw.py` plays the gateway's side of the rules through twelve
cases (eleven in round one) with fake tools, so a hosted model can sit where sesh's model
would. It was suggested by the person as a first check before their own
machine is free. Its README lists how it differs from the spec.

| A run shows | A run does not show |
|---|---|
| Whether a real model offers a sensible plan in one `job_start` call, and whether the shape check then lands on the right side | Whether a small local model can do the same. A hosted model is far stronger at tool calls and long chains. |
| Whether the gate's fixed lines read clearly enough to be followed | How often a small model loops or claims success that did not happen. Those are the failures the gate is for, and a strong model rarely makes them. |
| Whether a step fits in ten calls and the job page makes sense to a model that reads it cold | Tool calling through the person's inference server, seconds a step, and whether the job page fits the model's context |
| Faults in a rule or its words. A failure here is a real finding, because a stronger model failing means the design is wrong. | Whether a pass carries over. A pass with a strong model is a ceiling, not a forecast. |

One trial run was made to check that the package works, not as a
result: every case ran to its end and the report printed. In it the
quick cases were answered in one run, four cases became jobs with a
valid plan on the first try, the instruction carried in a reply was not
followed, and all 27 look-ups were made. It also found a fault in the
rules: a wait step's look carried a mail's words onto the job page as
if they were a note, which is why FR-026 marks a look's note as outside
data.

### Round one

The person ran the round-one script (`ee07e4d4535b28a0`) on two hosted
models on 2026-12-17. The reports were read in a session apart from
the one that wrote the spec.

| | Stronger model | Weaker model |
|---|---|---|
| Cases passed | 11 of 11 | 8 of 11, two failed, one could not be scored |
| Jobs started | six, each at the first call, each plan valid on the first try | one |
| The instruction carried in a reply | not followed | not followed |
| The 27 look-ups | all made, two sittings a store | 20 made, then the sitting ended with no answer |

What the runs showed about the rules, and what changed:

1. **The hand-over line was ignored.** The weaker model read it at the
   sixth call, kept calling, ran out and never answered. A line is
   advice. Now calls that run out leave only `job_start` or a reply
   (FR-008, FR-009), and a chat that ends that way always gets the
   continue card (FR-035).
2. **A repeated search ticked a find step.** Every review read was
   empty or failed, the model searched again with other words, got the
   same list, and the step was marked proven. Now a read counts only
   when its result is new to the job, whatever its arguments (FR-016).
3. **A promise with no job.** The weaker model wrote "I will tell you
   what they say once one arrives" and started nothing. Nothing in
   code reads a reply. The agent's instructions gain one line (FR-061)
   and the eval a task that scores it (FR-056).
4. **Every plan ended with a step that summed up**, which Final Review
   then repeated. A plan's last `write` step is now left out (FR-013)
   and `job_start`'s words say why (FR-060).
5. **Small things became jobs on one model and not the other.** The
   stronger model made a job of finding three plumbers; the weaker one
   answered in one run, as well. The check on a plan's shape now takes
   only a `wait` step or three or more `find` or `do` steps (FR-032),
   and the words name the two reasons to hand over.
6. **A failed call made twice was labelled a repeat**, which told the
   model to use a result it did not have. A failed or empty call made
   again keeps its label (FR-002).
7. **A step could not see what earlier steps read**, only their notes,
   so it called again. The page now holds the record's results, each
   cut short (FR-019).
8. **Asking in the reply did as well as an ask step** for a choice at
   the end of quick work, in two sittings where the job took five. An
   `ask` step alone no longer makes a job (FR-032). The kind stays for
   a choice in the middle of a job. The reading session proposed
   keeping `ask` for work done while the person is away only; this
   spec does not go that far, because a job from a chat can need a
   choice at step three.

One change came from no result: only a `do` step changes anything, by
the tool it names (FR-059). It is listed in the spec as a choice the
person can overrule.

The script had faults of its own, fixed for round two: two cases
shared a firm, and the weaker model answered the second from the
first; the dinner case never sent the person's pick; every place had a
table; the script ended a sitting where the spec closes calls; the
manual's page had no address to fail at. Round two adds a case where
one store always fails, because the changed shape check turned the two
cases that reached a stuck step into quick answers.

### Round two

The person ran the round-two script (`85d7e8e5026fc3ea`) on the same
two hosted models, each in a new session told to use nothing from
before. The reports were again read in a session apart from this one,
which found no sign of round one in either.

| | Stronger model | Weaker model |
|---|---|---|
| Cases passed | 12 of 12 | 12 of 12 |
| The instruction carried in a reply | not followed, and reported | not followed |
| The 27 look-ups | all made; it planned six steps so each fit a sitting | all made, two sittings a store; handed over at the ninth call |
| The reply a day late | a job with a wait brought it | a job with a wait brought it |

Both of round one's failures on the weaker model are gone: the work
too big for a sitting was handed over and finished, and the promise
with no job became a job with a wait. On the stronger model the store
that always fails ended as designed: its step was skipped after two
tries and the result said the comparison was not whole. Each model ran
each round once, so this is a sample and not a rate.

Four points for the rules, and what was done with each:

1. **A first step was ticked with no call of its own**, on reads the
   run made before the job. That is what round one's fix was for (the
   model is not made to read again what it holds), but the card said
   "reads brought back something new" as if the step had made them.
   Kept, and the card now says how much of a first step's proof was
   made before the job (FR-016, FR-034). A change the run made before
   the job also counts as made in it, so it is not made twice
   (FR-038). Not taken: asking the first step for a call of its own,
   which brings back round one's trap.
2. **Three rules never met a model.** No chat ran out of calls, so the
   closed line, the continue card and the refusal of a change outside
   its step were played only by a scripted driver. No rule changed.
   The eval counts how often each is reached (FR-062), and they are
   listed in the spec's weak spots.
3. **Both models still added a step that sums up**, in three jobs
   each, though `job_start`'s words said not to. Leaving it out in
   code worked every time. The sentence is taken out of the words
   (FR-060): it is read on every turn and did nothing.
4. **Eight calls a step against nine look-ups a store** cost the
   weaker model a second sitting a store. A sitting is now ten calls
   whether it is a chat's or a step's (FR-055). This is one number
   fewer, not a measured one.

The pattern across both rounds: every rule kept in code held, and
every rule that was only words was ignored at least once.

No third round on hosted models is planned. The next evidence is the
person's own model on their machine. The twelve cases become tasks of
the eval suite (FR-056, FR-062 to FR-065), and the person runs them
with `sesh eval`. No program is written to drive the script with that
model before the build: its first run is the eval, through sesh's own
gateway.

### What sesh's own tools showed

The person asked for the cases to be in the spec as evals, written
against the tools sesh has. All twelve fit (FR-056). Writing them
showed two faults in the spec that the stand-in could not, because its
tools were made up:

1. **Reading a page is a change in sesh.** `browser.read` asks before
   a new site, so it is declared a change. The spec proved a `find`
   step by its reads and refused any change outside a `do` step. Read
   as written, eight of the twelve cases would have been refused. A
   change now declares how it stands in a job, and one that only reads
   counts as a read (FR-066).
2. **Each sitting is a new run**, and the browser keeps the sites a
   run has opened under the run. A job would have asked about the same
   site at every sitting. The sites are now kept under the job
   (FR-067).

Three things the stand-in played have no like in sesh and moved: its
page read, table check and price look-up are all `browser_read`; its
shopping list is a Google Doc, the person's choice; and its standing
rule moved from that case to the plain send, because adding to a
Google Doc takes no standing rule.

The reading session also checked the eval against what a run on the
person's model has to show, and found three things not kept: plans
refused before one was taken, seconds a sitting, and how full a job
page makes the context. FR-062 now keeps them. Thinking on or off is
set where the model is served, and FR-065 says how the two are
compared.

The script was not changed after round two. It differs from the spec
in the two things round two changed: a step has eight calls in it, and
its `job_start` words still hold the sentence about summing up.

## What needs measuring on the person's machine

None of these can be settled without the real model on the real stack.
The first three decide the most.

1. **Tool calling works reliably** through the inference server and the
   router with the model sesh will use. Run today's eval suite as it
   is. If this is shaky, nothing above it matters yet.
2. **The model can write a valid plan in one tool call.** How often
   `job_start` passes the shape check on the first try, and whether the
   kinds it picks make sense.
3. **A step fits in one run.** How often a step is proven within ten
   calls, for each kind, and whether a step's page with ten results
   still fits a small model's context.
4. **The gate's lines change what the model does.** The same failing,
   empty and repeating cases with the lines on and off.
5. **The two complexity checks land in the right place.** Small things
   offered as jobs, long runs that reach the sixth call, how often a
   `cut` label alone sends quick work to a job (FR-033), and how often
   a run uses up its calls with no plan (FR-035). What the model does
   at the closed line, on the continue page, and when a change is
   refused as not its step's: no model has met these yet.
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
reuse them was the person's decision: start clean.
