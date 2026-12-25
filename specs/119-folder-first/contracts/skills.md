# Contract: a skill as a file

## Place

`skills/`, declared by `job`. Edit action: `skill_edit`.

## The file

```text
---
name: Saturday hike
---
Plan Saturday's hike: check the weather and the ferry, and ask me which trail.

## Steps

1. find: Check the weather
   Saturday's forecast for the hills
2. ask: Choose the trail
   You pick between the two
   question: Which trail: the ridge or the lake?
```

`skills/<slug>.md`. Read and composed only by `features/job/skill.rs`
(data-model.md "A skill's file"). Read strictly: anything else in the
file makes it no plan. What is read is checked by `plan::shape` for
the calling agent at every use. A file that is no plan starts nothing
and asks nobody.

## Tools and actions

| Action | Arguments | Who, where | Asks |
|--------|-----------|------------|------|
| `job_run` | `name` | an agent, any run it is offered in today | always, with the plan as the file has it; no standing rule |
| `job_skill` | `name` | an agent, any run | no; gives the request and steps |
| `job_change` | `name`; `request?`; `steps` | an agent, in a chat only | always, with the lines that differ; no standing rule |
| `save` | `id` of a job, `name` | the person, on a finished job's card | no further ask |
| `skill_edit` | `name`, `text`, `version` | the person, on the skill's page; the operator | no |
| `put_back` | `name`, `version` | the person, on the skill's page | no |
| `remove` | `name` | the person (a confirm on the page); the operator | no |
| `skills` | none | the operator; the person sees the card | no |

`recipes`, the recipes card and every use of the word go.

### `save`

As a recipe is saved today: only a job that is done with every step
proven and not itself begun from a skill; Final Review is left out of
the steps. Writes the file, kind `made`, and its `job_skill_counts`
row with `approved` at that version. A name whose slug is taken is
refused with words that say so; `skills` (30) a person.

### `job_change`

The one way an agent changes a skill (the owner, 2026-12-24: "One
save call"). The gateway composes the new text from `request` (or the
file's own) and `steps`, in the file's name. Refused before anyone is
asked: a text that is no plan for the calling agent; an unknown
skill; any run but a chat. The card shows each line that goes and
each that comes. The stored call names the version the card was made
against: on yes, if the file is still at it, the file is written
(kind `changed`) and `approved` moves; if not, nothing is written and
the person is asked again from the file as it stands.

### `skill_edit`

The whole text, the person's own, naming the version shown. Refused
over a newer version, with the file as it stands; refused with the
reason if it would not read as a plan or would change the slug.
Written as theirs; `approved` moves.

A name with no file makes the skill: the text is written as the
person's, kind `made`, and its `job_skill_counts` row is made with
`approved` at that version, as `save` does. The operator has it as a
command, which is how the eval sets up a skill (research.md R16).

### `remove`

The file is taken out in one change (history keeps what it said) and
the counts' row deleted. Jobs it started carry on. A schedule that
names it pauses at its next time.

## A schedule's use

A schedule's file names a skill with `Skill: <name>` in place of a
brief. When its time comes the schedule calls the core's hand-over
(`cx.runs()?.begin`), as it does for a recipe today: no planning run
and no ask. Job's `begin` refuses, and the schedule pauses
(`paused_why: skill`) and tells the person once, when:

- the file is gone;
- it does not read as a plan for that agent;
- its version is not `approved`: it was changed outside sesh, and the
  person has not approved it. The skill's page shows the difference
  with Approve and Put back.

A job already begun keeps the plan it began with.

## What no run does

A background run, a running job included, is offered no action that
writes in `skills/`: `save`, `skill_edit`, `put_back` and `remove`
are the person's, and `job_change` is refused outside a chat. A job's
own plan is its record; no plan file is written.

## Cards

The skills card (replaces recipes): each skill with how often it was
used and proven, and a line first when it failed twice in a row, as
today. A skill's page: the plan drawn as a job's steps are, Edit,
History (each change with when, where it came from, before and
after, Put back), Remove; "does not read as a plan" with the line,
and Approve and Put back, when the file was changed outside sesh. The
ask for `job_change`: the lines that differ. Fixtures hold hostile
text in a name, a request, a step's title and a question. One phone
screen each.

## Tests that must exist

- a saved skill's file reads back as the job's plan; a name taken is
  refused;
- `job_run` shows the plan as the file has it and asks every time;
- a file that is no plan starts nothing and asks nobody, from a chat
  and from a schedule;
- `job_change` asks with the difference; a yes after the file moved
  on writes nothing; a change that is no plan, or renames, is refused
  before anyone is asked; refused outside a chat;
- a background run, and a running job, cannot make, change or remove
  a skill;
- a skill changed on the server's disk is not begun by a schedule
  until approved, and `job_run` in a chat shows it as it stands;
- removing a skill pauses the schedule that names it and leaves its
  jobs running.
