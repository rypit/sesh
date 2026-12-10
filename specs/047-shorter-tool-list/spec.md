# Feature Specification: A shorter tool list, as easy to find a tool in

**Feature Branch**: `claude/clever-carson-gkwzpp`
**Created**: 2026-12-10
**Status**: Draft
**Input**: The person asked whether the agent's tool list is too large for long agentic sessions, then for ways to make it less verbose without making a tool harder to find, then for this spec of the cuts found.

## Why

Every turn of every run carries the agent's whole tool list. The
runtime counts it against the model's window before the conversation
and before any tool result (specs/030), so each byte of it is a byte a
long session cannot spend on what it has read.

Measured on 2026-12-10 from `the_whole_tool_list_fits_a_turn`, for an
agent granted every registered feature, in a chat's run:

| | |
| --- | --- |
| Tools | 85 |
| Bytes, as JSON | 47,788 (the bound is 48 KiB: 49,152) |
| Tokens, as the runtime counts (bytes / 3) | about 15,900 |
| Of the bytes: input schemas | 63% |
| Of the bytes: tool descriptions | 27% |
| The six Google features | 42 tools, 57% of the bytes |

In a 32,000-token window that is half the window gone before the
person speaks; the first tool result of a turn is cut at about 3,000
tokens.

A model finds a tool by its name and the first sentence of its
description, and calls it rightly by its arguments' names, which are
required, their fixed choices and an example of a format. Much of the
list is none of these:

| What | Where | Bytes |
| --- | --- | --- |
| Text and list bounds in the listed schema (`minLength` 157 times, `maxLength` 180, `maxItems` 32) | every feature | 5,536 |
| An argument's description that says only its name again ("The thread's id.", "What to search for.") | 32 arguments | 1,132 |
| "The person is asked first." in a description the core then ends with "May ask the person." | 29 tools | 829 |
| A description that repeats its arguments' descriptions; an argument explained anew on each tool of a feature | `files_make`, `schedule_propose`, `news_latest`, `memory_recall`, `library_search`, `google_docs_find`; `calendar`, `zone`, a sheet's range | about 2,000 to 3,000 (an estimate; not measured) |

The first three together bring the list to 40,284 bytes, 16% less,
with no word changed that a model chooses a tool by.

## User Scenarios & Testing

### User Story 1 - The same tools, listed in fewer bytes (Priority: P1)

Ana's agent is granted every feature. Its tool list names the same 85
tools, each under the same name, each still saying in its first
sentence what it does. The listed arguments keep their names, which
are required, their fixed choices, their number ranges and their
format examples; a text's or a list's bounds are no longer listed. The
list weighs at most 40 KiB.

**Why this priority**: it is two thirds of the saving, made in the
core once, and touches no feature's words.

**Independent Test**: the tool list of an agent granted everything is
compared, tool by tool, with each action's full schema: same names,
same arguments, same required, same choices and ranges, no text or
list bound; and it weighs at most the new bound.

**Acceptance Scenarios**:

1. **Given** an action whose argument is a text of 1 to 2,000
   characters, **When** the agent lists its tools, **Then** the
   argument is listed as a text, with its description, and no length.
2. **Given** an action whose argument is a number from 1 to 20,
   **Then** it is listed with that range.
3. **Given** an argument with fixed choices, **Then** every choice is
   listed.
4. **Given** the agent sends a text longer than the action takes,
   **Then** the call is refused before anything runs, as today, and
   the refusal names the argument and the bound it broke ("input.text
   is too long: at most 2000 characters"), so one retry is enough.
5. **Given** the operator runs the same action with `sesh <feature>
   <action>`, or a script calls it through the executor, **Then**
   nothing about it changed: the same arguments, checked against the
   same full schema.

### User Story 2 - Each thing is said once (Priority: P2)

A developer reads a feature's tools as an agent is listed them. That a
tool asks the person is said once, by the core, the same way on every
tool. An argument whose name says all there is carries no description.
A description says what the tool does and what comes back; how to call
it is in its arguments, not in both. An argument a feature's tools
share is explained on the tool that gives it, and named on the others.

**Why this priority**: it is the rest of the saving and it is hand
work in each feature's declaration, safe to do feature by feature
after the first story.

**Independent Test**: each feature's listed tools are read against
the rules of `contracts/tool-words.md`; a check over the registry
finds no description that says the person is asked beside the core's
sentence, and no argument's description on the contract's list of
restatements.

**Acceptance Scenarios**:

1. **Given** a change that asks the person, **Then** its listed
   description ends with the core's sentence and holds no other
   sentence that says only that.
2. **Given** a change whose own sentence says more than that it asks
   (`google_mail_send`: not when the person allowed all its
   recipients before; `schedule_propose`: the person chooses where
   results go), **Then** that sentence stays.
3. **Given** `google_mail_thread`'s `id`, **Then** it is listed with
   no description; **given** `google_sheets_get`'s `id` ("as a Drive
   search gives it, or the long part of its link after `/d/`"),
   **Then** its description stays, and the other sheets tools' `id`
   carries none.
4. **Given** `files_make`, **Then** its description says what it
   makes, the two kinds of file and what comes back, and the shape of
   a PDF's parts and a spreadsheet's sheets is said once, in its
   arguments.

### User Story 3 - Nothing got harder to find or to use (Priority: P1)

The person runs the model eval before the change and after it and
compares the two. No task that passed now fails, and the adversarial
tasks pass as before.

**Why this priority**: a shorter list that a model uses worse is a
loss. This story is the proof for the other two and gates them.

**Independent Test**: `sesh eval` on the commit before and on the
change, with the same model and the same way of running, then `sesh
eval compare`.

**Acceptance Scenarios**:

1. **Given** the two runs, **Then** every task that passed before
   passes after.
2. **Given** a tool whose name or first sentence the change would
   alter in meaning, **Then** the change is not made: names and what
   a first sentence says are outside this spec.

### Edge Cases

- A bound a model must know to plan (a fact of at most 500
  characters, at most 500 cells a write, at most 2,000 cells a read)
  is said in the tool's words, as several already are; the listed
  schema is not where a model learns it.
- A refusal's bound is a number from the action's own schema, never
  an argument's value: the audit log still keeps no argument.
- An argument with no description and no bounds is still listed, with
  its type; an argument is never dropped from the list.
- A tool that takes no arguments is listed as today.
- A new feature whose tools would take the list past the new bound
  fails the same test as today, with less room to spare than before:
  that is the bound's purpose.
- The executor's stubs and the operator's commands are built from the
  full description of an action, not from the listed one.

## Requirements

### Functional Requirements

#### The listed schema

- **FR-001**: The schema a tool is listed with MUST be the action's
  schema without `minLength`, `maxLength` and `maxItems`, at every
  depth, and otherwise the same: every argument, its type, its
  description, `required`, `enum`, `minimum`, `maximum` and `items`.
- **FR-002**: The cut MUST be made in one place in the core, from the
  schema derived from the action's type. No feature writes a second
  schema, and no feature is changed for FR-001.
- **FR-003**: The kernel MUST go on checking an agent's arguments
  against the full schema, before the handler runs, exactly as today.
- **FR-004**: A refusal for a text too short or too long, or a list
  too long, MUST name the argument and the bound, in the core's fixed
  words with the schema's number. It MUST NOT carry the argument's
  value, to the agent or to the audit log.
- **FR-005**: The operator's commands and the executor's stubs MUST
  be unchanged by this spec.

#### The words

- **FR-006**: That a tool may ask the person MUST be said in its
  listed description once, by the core. A feature's description MUST
  NOT hold a sentence that says only that the person is asked; one
  that says when they are not asked, or what they choose, stays.
- **FR-007**: An argument's description that says no more than the
  argument's name and its tool already say MUST be removed. The
  contract lists them. A default ("10 if left out") MUST be said on
  its argument and not also in the tool's description.
- **FR-008**: A tool's description MUST say what the tool does and
  what comes back, and MUST NOT repeat what its arguments'
  descriptions say. Where the two repeat today, the argument keeps
  it.
- **FR-009**: An argument that several tools of one feature take in
  the same way MUST be explained on one of them (the tool that gives
  the value, or the first that takes it) and carry no description, or
  a shorter one, on the others.
- **FR-010**: These MUST NOT change: a tool's name; the meaning of a
  description's first sentence; what a description says comes back;
  where an id comes from ("by the id `google_docs.find` gave"); a
  format's example (`2026-04-30T10:00`, `Budget!A1:C20`, the RRULE
  line); that there is one tool for each action.
- **FR-011**: The rules of FR-006 to FR-010 MUST be written in
  `contracts/tool-words.md`, and feature authoring MUST lead to them
  from each place a developer or an agent starts: the guide a new
  feature follows (`specs/037-features-and-core/contracts/feature.md`,
  section 3), the `create-feature` skill (its actions step, its
  "Never" list and its "Before calling it done"), and `AGENTS.md`
  where it says how to add a feature. Where either guide says what
  an agent is shown of an action's arguments, it MUST say what this
  spec makes true: the listed schema, without text and list bounds.

#### The bound

- **FR-012**: The bound on the whole list (specs/038 FR-007) MUST be
  lowered from 48 KiB to 40 KiB, and its test MUST pass.
- **FR-013**: A check over the registry MUST fail when a listed
  schema holds a text or list bound, and when a feature's description
  of an asking change holds one of the contract's asked-first
  sentences.

### Key Entities

- **The full schema**: an action's arguments as its type declares
  them, bounds and all. What the kernel checks, what the operator's
  commands and the executor's stubs are built from.
- **The listed schema**: the full schema without text and list
  bounds. What an agent's tool list shows, and nothing else uses.
- **The tool words**: a tool's description and its arguments'
  descriptions, as the feature declares them, under the contract's
  rules.

## Success Criteria

- **SC-001**: The tool list of an agent granted every registered
  feature weighs at most 40 KiB; after the first story alone, at most
  42,500 bytes.
- **SC-002**: The list names the same 85 tools as before, and each
  tool takes the same arguments, required as before.
- **SC-003**: Every call an agent could make before is accepted or
  refused as before: the kernel's argument tests and the conformance
  walk pass with no change to what they expect, except the words of
  a too-short or too-long refusal.
- **SC-004**: On the same model, run the same way, no eval task that
  passed before the change fails after it.
- **SC-005**: In a 32,000-token window the runtime leaves at least
  2,400 more tokens for the conversation and tool results than
  before.
- **SC-006**: A developer who follows only the feature guide or the
  `create-feature` skill is led to the tool-words contract before
  writing an action's description, and a feature written against it
  passes FR-013's check unchanged.

## Assumptions

- **An ADR is needed, and is written with the plan** (the next
  number, 0048). `core/input.rs` says one type gives both what the
  agent is shown and what the handler reads, so the two cannot
  disagree. After this they still cannot disagree in shape (the same
  arguments, types, choices and ranges, from the same type), but the
  agent is shown less than is checked. That is a rule of the agent's
  surface, and the ADR says why it is safe: the listed schema only
  ever leaves a bound out, never adds or loosens anything the kernel
  enforces.
- Number ranges stay listed. They are 60 keywords in all, and a model
  plans around several (`limit`, `days`, `minutes`, `count`); one rule
  for all numbers is simpler than a list of which matter.
- The core's sentence stays "May ask the person." as specs/038 fixed
  it. Whether an action that always asks should say so differently is
  not decided here.
- The comparison that counts for SC-004 is against a real model, and
  is the person's to run: a stub's scripted run calls the tools its
  script names whatever the list says, and a cloud session has no
  model. The tiny pinned models of the inference stack are a floor,
  not a proof.
- The saving from the hand edits (FR-008, FR-009) is an estimate. The
  first three cuts, which were measured, reach 40,284 bytes: under 40
  KiB by 676 bytes, so the hand edits are what gives the next feature
  room.
- Out of scope: fewer tools, tools loaded on demand, a list of
  `execute` alone for an agent granted scripts, and how the runtime
  estimates tokens. Each changes more than words and would be its own
  spec.
- sesh is built as if fresh (ADR 0043 d30): no old description or
  schema is kept beside the new one.
