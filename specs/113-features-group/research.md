# Research: The features group

Each entry: what was decided, why, and what else was weighed. Read
from main at 5334c8f.

## R1. Where the core names a job or a schedule today

**Found.** Outside comments and tests, the core's code branches on a
run's kind in sixteen places and holds either word as a literal in
nine queries:

- `core/runs/mod.rs`: `SourceKind`, `StartedBy::{Schedule, Job}`,
  `entries_of(kind, ..)`, `already_made` (`source_kind = 'job'`),
  `follow` (`== Schedule`), `later_run`.
- `core/runs/source.rs`: `Background`, on `Due`, `Ended`, `resume`,
  `named`.
- `core/runs/scheduler.rs`: `start_due` (kind from `Due`),
  `start_queued` (no record for a job; the schedule's guard), `go`
  (the identity block's kind), `finish` (a job's status), `audit`.
- `core/runs/handle.rs`: `cancel_runs(kind, ..)`, `record_status`.
- `core/cx.rs`: `RunOf::kind`, `under`, `job`.
- `core/agents/mod.rs`, `mcp.rs`: `Settings::budget(kind)`.
- `core/agents/observe.rs`: `reserve` (a job's script), `sitting`.
- `core/kernel/mod.rs`: `allowed`, `repeated`.
- `core/kernel/lists.rs`: `lists`, `close_list`.
- `core/cards/ask.rs`: "Your job" / "Your schedule"; `chat_of_ask`.
- `core/cards/mod.rs`: the gallery's ask made in a job's run.
- `core/takes.rs`: nine `job_*`/sitting methods, four `work_*`.
- `core/tables.rs`: two CHECKs and an index on `runs`.
- `sesh-core`: `identity::Kind::{ScheduledRun, Job}`,
  `GatewaySettings::{job_deadline_secs, job_max_calls}`.

`crates/sesh-cli/tests/principles.rs` excuses `"job"` and `"schedule"`
in `core/runs/mod.rs` and `core/runs/source.rs` as "the core's own
vocabulary for its runs".

Features other than the two also read a run's kind: `memory` (a
remembered fact's place: `chat`, `schedule`, `job`; and "unattended")
and `browser` (`began_under`).

## R2. A run's kind

**Decision.** The feature's id on the run (`runs.feature`), none for a
chat's. No second value.

**Why.** The column exists and is already what the scheduler uses to
find a run's source. A kind beside it would have to agree with it; it
is the old enum renamed. The audit row's words are unchanged because
the two features' ids are the two kinds' words.

**Weighed.** (a) Keep `source_kind` as free text holding the feature's
id: two columns for one fact. (b) A closed enum of shapes
(`Alone`, `Sittings`) stored on the run: the shape is the feature's to
declare, and can change with the code; storing it would freeze it on
old rows.

## R3. What a feature declares of its runs

**Decision.** One struct of plain data beside the source: `called`,
`turn`, `sittings: Option<Sittings { script, steps, lists }>`,
`latest_only`.

**Why.** The sixteen branches fall into two groups. Eight are one idea
seen from eight sides: every run for one id is a sitting of the same
piece of work (one status, a change made once, what features keep
under it, no record carried by a follow-up, no hand-over from it).
Three more are choices a feature with sittings makes each on its
own, and today's job makes all three (a script's own budget, steps,
lists). One is the schedule's alone (`latest_only`). Two are words.
Declaring the idea once and the choices each on their own says what is
so; eight booleans would let a feature declare a contradiction (a
shared status without a shared guard against a change made twice).

**Weighed.** (a) Methods on `RunSource` with defaults: `allows` is
already one, and the kernel must open a transaction to call it; a
declared flag lets a schedule's run skip that, as today. (b) Leaving
the flags on the `Takes` declaration: a feature could then take work
without starting runs, and the flags are about its runs.

**The script budget.** The owner's answer puts "time and call limits"
with the feature. A feature already has settings of its own, read with
bounds (`[gateway.features.<id>]`): the job feature declares
`script_secs` and `script_calls` there and its `Sittings::script`
names the two keys. The operator's `gateway.job_deadline_secs` and
`gateway.job_max_calls` go with no alias (ADR 0043 d30). Bounds and
defaults are today's.

## R4. A declaration of parts, in a `static`

**Decision.** Four parts and `Feature::NONE`, struct-update syntax,
`about: &'static Words`.

**Tried on the pinned toolchain (1.97).**

- `Feature { offers: …, ..Feature::new("a", Words::new("…")) }` in a
  `static`: refused, E0493 ("destructor of `Feature` cannot be
  evaluated at compile-time"). `Words` owns a `Vec` in its filled
  form, so any `Feature` holding one by value has a destructor, and
  the rest of the base would be dropped at compile time.
- A `const fn` builder (`Feature::new(…).offers(Offers { actions: &[…] })`):
  the methods build, but an action list written inline as an argument
  is refused (E0493 on `[Action; 1]`): only a `&[…]` written directly
  in the static's own initialiser is kept for the program's life.
  Every feature would have to name its action list in a second item.
- `about: &'static Words`, every other field a reference, a function
  pointer, an `Option` of one or a flag: builds, in a normal build and
  a test build with the `#[cfg(test)] seed` field. `Feature` is then
  `Copy`, which the tests that build a variant of a real feature
  (`..super::weather::WEATHER`) already need of every field but
  `about`.

**Why parts and not traits.** A declaration is data the core reads in
many places; parts keep it data. The owner asked for composition where
idiomatic; struct-update over a `NONE` constant is how the declaration
already treats `Hooks` and `Schema`.

**Which field goes where.** As the owner agreed (offers: actions,
cards, settings; reaches: outside, credentials, purposes, session;
keeps: schema, searchable, searches, files, shelf; background:
deferred, runs, takes), with two the review left open: `empties`
(rules about its reads' results) with what it offers; `knows` (the
contacts it keeps and answers for) with what it keeps. `hooks` stays a
part of its own, as it is.

## R5. The hand-over methods

**Found.** Thirteen on `Cx` in `core/takes.rs`, guarded two ways: nine
refuse a feature without `takes` (`take_run`, `job_calls`, `job_made`,
`tool`, `tool_takes`, `sitting_spent`, `ran_out`, `sitting_of`,
`sitting_calls`), four a feature without `runs` (`work_unfinished`,
`work_left_by`, `work_known`, `work_begin`). `began_under` is open to
any feature. Callers: `features/job` (22 calls), `features/schedule`
(4), `features/browser` (1).

**Decision.** One handle, `cx.runs()`, seven questions and one number
(plan D4).

**Why these merges.** `sitting_of`, `sitting_spent` and `ran_out` are
three reads of the run a call is in, two of them the same counts over
`run_calls`. `job_calls` and `job_made` are the two halves of a
record and are asked together in the two places a step is judged.
`tool` and `tool_takes` resolve the same tool twice. `work_unfinished`
and `work_left_by` are one question the schedule asks in one line.

**Weighed.** Splitting `record` to save one query where only the
calls are wanted (a job's page): one more indexed read per due job per
pass, on a path that already makes five; not worth an eighth question.

## R6. Google's tools and services

**Found.** Six features. Five reach hosted tool servers through
`cx.mcp` (calendar, docs, mail, sheets, slides) and hold `TOOLS`
constants nobody enforces; `google_contacts` reaches the People API
through `cx.rest`. Drive is reached by three (docs maps five of its
tools; sheets and slides ask only `get_file_metadata`), each declaring
the seam's `DRIVE`. `Grant::services` is each feature's hand-written
list, Drive's two ids copied into three. Each has `actions::status`;
five have `client::missing`. Their answers differ: `server` (four),
`servers` (docs), neither (contacts).

**Decision.** Plan D5 and D6.

**Why the tools sit on `Outside`.** It is where a feature already
says what it reaches, and `cx.mcp` already takes the component: the
rule needs no new handle. Since `DRIVE` is one constant shared by
three, each feature declares its own copy with its own tools, by
struct update (`Outside` is `Copy`).

**Why the command keeps its name.** `sesh <feature> status <owner>` is
in the stack tests and earlier specs, and the CLI lists a feature's
commands from its actions. One `Action` constant of the core's, listed
by each feature with a grant, keeps all of that with no new route. The
walk checks none is forgotten.

**Weighed.** (a) The kernel adding the action to every feature with a
grant: 29 places read a feature's actions; a hidden action in some of
them is the kind of special case this spec removes. (b) One command
of the core's (`sesh grants status <owner>`): changes what the
operator types, for nothing.

**What "refused" is.** A tool not declared is the feature's own bug.
`Refusal::Unavailable` with fixed words ("this isn't available right
now") is what an agent reads for a fault of the gateway's; a log line
names the feature and the tool. Nothing is sent, and the grant's token
is not read.

## R7. The tests' harness

**Found.** The core's tests use one test feature, `probe`, whose
source makes rows of `probe_due` due, each row saying `job` or
`schedule`. 33 places in the core's tests name a kind.

**Decision.** A second test feature in `core/testing/probe.rs`,
declaring sittings with a script budget, steps and lists, whose source
reads the rows that said `job`; `probe` keeps the rest and declares
`latest_only`. The tests' expected values stay; where one named the
kind `job` in an audit row it names the second feature's id.

## R8. What the folder store branch redoes

`feature/folder-store` is not touched. When it is rebased onto this:

- its job and schedule code that calls the old methods (21 places):
  `job_calls`/`job_made` to `runs()?.record`, `sitting_*`/`ran_out` to
  `here`, `work_*` to `unfinished`/`known`/`begin`;
- its uses of `Background::` and `InJob` (62): `Due` and `Ended` have
  no kind; `InJob` is `InStep`;
- the `folders: &[]` line it adds to every declaration: the field
  joins `Keeps`, and a feature that has none says nothing;
- its declarations, which it edits in a few lines each, take the parts'
  shape (the script used here can be run over them again).

Nothing in its Google features.

## R9. The other build threads

- specs/111 (PR 271): `core/effects.rs`, `core/relay/`. No file in
  common but tests' helpers.
- specs/112 (kernel group): `core/asks.rs`, `core/lists.rs`,
  `core/confirm.rs`, `core/kernel/stored.rs`, `core/cx.rs`
  (`Cx::new`), `core/audit.rs`, and it drops `Cx::record_status`. In
  common: `core/kernel/lists.rs` (two conditions here), `core/cx.rs`
  (`RunOf` here), `core/runs/handle.rs` (`record_status`: dropped here
  too, the same lines), `core/takes.rs` (`Cx::new` call sites). Small
  merges either way.
