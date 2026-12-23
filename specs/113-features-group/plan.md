# Implementation Plan: The features group

**Branch**: `claude/features-group-ca6i2l` | **Date**: 2026-12-23 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/113-features-group/spec.md`

## Summary

Three findings of the architecture review, built as one change against
main, with nothing a person or an agent can see changed.

1. **A run belongs to the feature that started it.** The core's
   `SourceKind {Chat, Schedule, Job}`, `Background {Schedule, Job}` and
   the column `runs.source_kind` go. A run's row already holds the
   feature whose source started it (`runs.feature`, none for a chat's):
   that is its kind. What the core branched on by kind in sixteen
   places is declared by the feature beside its source
   (`Runs { source, called, turn, sittings, latest_only }`), and the
   core reads the declaration. The job feature's script budget becomes
   two of its own settings. `InJob` becomes `InStep`.
2. **A few questions about a feature's own runs.** The thirteen
   hand-over methods on `Cx` become one handle, `cx.runs()`, with seven
   questions, none named for a job; `began_under` stays as it is.
3. **Google's tools declared once.** `Outside` gains `tools` and
   `services`. `cx.mcp` refuses a tool the feature did not declare for
   that server; a grant's `services` list goes and the connect card
   reads the feature's declared services; the six `status` actions and
   `missing()` functions become one action the core provides
   (`grants::STATUS`).
4. **A declaration made of parts.** `Feature` becomes `id`, `about`,
   `offers`, `reaches`, `keeps`, `background`, `hooks`, `test_only`,
   each part with a `NONE`, a feature written with struct-update
   syntax over `Feature::NONE`. The core provides `Surfaces::TOOL` and
   its three siblings and the `asked!` macro.

ADR 0108 records what changes of ADR 0043 (d7, a run's kinds; d10, the
declaration) and of ADR 0045 (a grant's services). It is written in
task T002.

## Technical Context

**Language/Version**: Rust 1.97 (the pinned toolchain), `#![forbid(unsafe_code)]`; the gateway crate (`crates/sesh-gateway`), the shared types (`crates/sesh-core`) and the principles check (`crates/sesh-cli/tests/principles.rs`).

**Primary Dependencies**: none new.

**Storage**: Postgres. The core's one schema step changes in place (`runs` loses `source_kind`; `started_by` is `chat`, `source` or `answer`; the index `runs_source` is on `(feature, source, id)`). sesh is built as if fresh (ADR 0043 d30): no migration.

**Testing**: `cargo test` (unit, kernel, conformance, feature tests against the tests' Postgres, `make test-db`), `make check`, and CI's stack groups. Tests first: each new guarantee has a test seen failing; each behaviour that must not change is held by the tests that exist, whose expected values stay.

**Target Platform**: the gateway's container; nothing of the stack's layout changes.

**Project Type**: a restructuring of the trusted plane's one service.

**Performance Goals**: no new query on a call's path except one registry lookup by feature id. A schedule's run is asked nothing before a call that it is not asked today.

**Constraints**: every observable behaviour of jobs and schedules stays (FR-006); the component map passes with no row changed (FR-019); what the gateway prints of its features, schema and commands is the same but for the status command's one shape (FR-023).

**Scale/Scope**: about 120 files of the gateway: 20 declarations (18 features, 2 test-stack features), 6 test declarations in the core's harness, the run model (`core/runs/`, `core/takes.rs`, `core/cx.rs`, `core/agents/`, `core/kernel/`, `core/cards/ask.rs`, `core/tables.rs`), the outside caller (`core/mcp_out.rs`, `core/grants.rs`, `core/cards/connect.rs`), `sesh-core`'s settings and identity block, and their tests.

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1 (unchanged).*

- **I. The control plane is the only trusted zone**: every rule stays in the gateway. A feature's declaration is code of the trusted plane, as before; what it newly declares (how its runs stand, which tools it calls) is read by the core, never by an agent. PASS.
- **II. One way out**: narrowed. `cx.mcp` now refuses a tool the feature did not declare, where before only the host was held. PASS.
- **III. Agents never see secrets**: untouched; a grant's token stays the core's. The status action returns two booleans and tool names, as the six did. PASS.
- **IV. Per-user isolation**: every new query is over the owner's rows, in the owner's transaction; each question of `cx.runs()` is further held to the asking feature's own runs. The conformance walk's cross-owner checks run over the same actions. PASS.
- **V. Side effects need approval**: no action's gate changes. the core's `asked!` builds the same `Change` the five macros did; the conformance walk reads every change's rules as before. A listed change is listed under the same conditions (a run of a feature that declares lists). PASS.
- **VI. Agent-authored content never becomes trusted implicitly**: nothing an agent writes reaches a declaration. The identity block gains one input, a fixed line from a feature's declaration, which no agent writes; the principles check on the block's inputs is updated to name it. PASS.
- **VII. Local-first**: no new outside service; Google's servers are reached by the same modules. PASS.
- **VIII. Adopt before build**: the component map passes with no row changed (FR-019). `google_drive`'s seam still holds Drive's host; each feature declares its own tools on it. PASS.
- **IX. Swappable inference**: untouched. PASS.
- **X. Every guarantee is executable**: the check that the core names no feature loses an exception and gains a pattern (it gets stricter); new tests: an undeclared tool is refused, a feature with a grant offers the core's status, a feature without runs is refused each question, a test feature that declares sittings is treated as a job is. No check is removed or loosened; where the constitution's Sync Impact Report names a check by function name, the name stays. PASS.
- **XI. sesh knows what it did**: the record of an outside change, and a job's guard against a change made twice, are read by feature and id where they were read by kind and id; same rows, same answers. `a_do_step_whose_tool_doesnt_confirm_needs_a_look` and the kernel's four checks pass unchanged. PASS.
- **Development Workflow**: this spec goes through specify, clarify, plan, tasks, analyze, checklist, implement. An ADR is needed (AGENTS.md step 3: a decision of ADR 0043 on what the core's run model is, and the gateway's rule on what `cx.mcp` may call, change): ADR 0108, written in task T002.

No violation; Complexity Tracking is empty.

## Decisions

### D1. A run's kind is `runs.feature` (FR-001, FR-006, FR-008)

- `runs.source_kind` and its index go. `started_by` is `chat`, `source`
  (a feature's source made it due) or `answer`. `feature` is NULL for a
  chat's run and for an answer's run that follows one; else the
  feature's id. Checks: `started_by <> 'chat' OR feature IS NULL`;
  `started_by <> 'source' OR feature IS NOT NULL`. Index
  `runs_source ON runs (feature, source, id)`.
- `SourceKind`, `Background` and `StartedBy::{Schedule, Job}` go.
  `StartedBy` is `Chat { chat }`, `Source` or `Answer { ask }`.
  `Run::is_chat()` stays; `Run::about_chat()` (no feature) replaces
  `source_kind == Chat`.
- Every query that read `source_kind = 'job' AND source = $1` reads
  `feature = $f AND source = $1` with the feature's id as a parameter;
  `source_kind <> 'chat'` becomes `feature IS NOT NULL`. No query holds
  a feature's id as a literal.
- A run's audit row keeps `"id": "job"` or `"schedule"` and its reason's
  `(job)`, `(schedule)`, `(chat)`, `(answer)`: they were the kind's
  word and are now the feature's id, which is the same word.
- `Due`, `Ended`, `RunSource::resume` and `RunSource::named`, and
  `Cx::cancel_runs` lose their `kind` argument: the feature is the one
  whose source is asked or whose `Cx` it is.

### D2. What a feature declares of its runs (FR-002 to FR-005)

In `core/runs/source.rs`, re-exported by `core/declare.rs`:

```rust
pub struct Runs {
    pub source: &'static dyn RunSource,
    /// On an ask's card, which of its things asked: "Your schedule".
    pub called: Words,
    /// The identity block's line for one of its runs.
    pub turn: &'static str,
    /// Every run for one id is a sitting of the same work; `None`:
    /// each run stands alone.
    pub sittings: Option<Sittings>,
    /// An answer's follow-up is dropped once a later run for the same
    /// id has started (ADR 0043 d19's guard).
    pub latest_only: bool,
}

pub struct Sittings {
    /// A script's own time and calls in a sitting, as two of the
    /// feature's own settings; its calls then take no place among the
    /// sitting's (specs/100 FR-008, specs/102 FR-001).
    pub script: Option<Script>,
    /// The source is asked before each call whether the step it is at
    /// may make it (`RunSource::allows`, specs/093 FR-059).
    pub steps: bool,
    /// A change that lists is listed, and the list is put to the
    /// person as one ask when the run ends (specs/100).
    pub lists: bool,
}

pub struct Script { pub secs: &'static str, pub calls: &'static str }
```

`Feature.background.runs` is `Option<&'static Runs>`. The kernel finds
a run's declaration by `runs.feature` (`Kernel::runs_of(&Run)`); a run
whose feature is no longer registered has none and is treated as
standing alone.

What sittings mean in the core (each was a `SourceKind::Job` branch):

| Where | What |
| --- | --- |
| `kernel/mod.rs` `repeated` | a change an earlier sitting made is answered as already made |
| `runs/scheduler.rs` `finish` | the status covers every sitting of the work |
| `runs/scheduler.rs` `start_queued` | a follow-up gets no record of the run before |
| `cx.rs` `in_run` | `under` is `<feature>:<id>` for every sitting (`job:<id>`, as today) |
| `agents/observe.rs` `sitting` | no hand-over line, no hand-over tool named |
| `agents/observe.rs` `reserve`, `agents/mcp.rs` | with `script`: a script's own budget; its calls take no place |
| `kernel/mod.rs` `allowed` | with `steps`: the source is asked before each call |
| `kernel/lists.rs` | with `lists`: a listing change is listed; the list closes into one ask |

`latest_only` is the schedule's guard in `runs/mod.rs` `follow` and
`runs/scheduler.rs` `start_queued`. `called` replaces the match in
`cards/ask.rs`. `turn` replaces `identity::Kind::{ScheduledRun, Job}`:
`sesh_core::identity::Kind` is `Chat` or `Away(&str)`, the line given
by the caller. A follow-up to an ask a chat's run made, which no
feature started, gets the core's own line (`identity::AWAY`): the
words such a run was told before.

The job feature declares `script_secs` (default 180, 1 to 240) and
`script_calls` (default 500, 1 to 2000) among its settings;
`GatewaySettings::{job_deadline_secs, job_max_calls}` and
`agents::Settings::{job_deadline, job_max_calls, budget}` go. The
conformance walk checks a declared `Script`'s keys are settings of the
feature.

### D3. `InStep` (FR-007)

`InJob` is renamed `InStep` and `Change::in_job` `in_step`, with the
same four values. `runs::Stands` is unchanged.

### D4. `cx.runs()` (FR-010 to FR-013)

`core/takes.rs` keeps `Takes`, `Works`, `Begin`, `Call`, `Made`,
`ToolOf`, `Took`, `RanOut` and `Cx::began_under`. The thirteen methods
become:

```rust
impl Cx<'_> {
    /// Refused unless the feature declares runs or takes work over.
    pub fn runs(&self) -> Result<RunsOf<'_, '_>, Refusal>;
}

impl RunsOf<'_, '_> {
    /// The calls a sitting may make.
    pub fn calls(&self) -> i64;
    /// The run this call or hook is in; `None` outside a run.
    pub async fn here(&self) -> Result<Option<Here>, Refusal>;      // takes
    /// Every call and change of the runs this feature started for
    /// `id`, and, for a feature that takes work, of the run taken.
    pub async fn record(&self, id: &str) -> Result<Record, Refusal>;
    /// The run this call is in becomes `id`'s.
    pub async fn take(&self, id: &str) -> Result<Option<Took>, Refusal>; // takes
    /// A tool of `agent`'s own, as a plan may name it.
    pub fn tool(&self, agent: &AgentId, name: &str) -> Option<ToolOf>;   // takes
    /// Whether work is unfinished: `began`, if given, or what the last
    /// run this feature started for `source` handed over.
    pub async fn unfinished(&self, source: &str, began: Option<&str>) -> Result<bool, Refusal>; // runs
    pub async fn known(&self, name: &str) -> Result<bool, Refusal>;      // runs
    pub async fn begin(&self, b: &Begin) -> Result<String, Refusal>;     // runs
}

pub struct Here { pub run: RunId, pub of: Option<String>, pub spent: bool, pub ran_out: Option<RanOut> }
pub struct Record { pub calls: Vec<Call>, pub changes: Vec<Made> }
impl ToolOf { pub fn takes(&self, args: &Value) -> bool }
```

Seven questions and one number. `here` answers `sitting_of`,
`sitting_spent` and `ran_out` from one query; `record` answers
`job_calls` and `job_made`; `tool` answers `tool` and `tool_takes`;
`unfinished` answers `work_unfinished` and `work_left_by`. Each guard
(`// takes`, `// runs`) is today's. `record`'s query is held to
`runs.feature = <the asking feature>`; the taken run
(`runs.taken_by = id`) is added only for a feature that declares
`takes`.

### D5. `Outside::tools`, `Outside::services` and `cx.mcp` (FR-014 to FR-016, FR-019)

- `Outside` gains `tools: &'static [&'static str]` (the tools called
  on a tool server; empty for any other service) and
  `services: &'static [&'static str]` (what must be turned on for it
  at the authority, by the authority's own ids).
- `cx.mcp(component, tool, ..)` finds the feature's declared `Outside`
  for `component` and refuses, before the grant's token is read, a
  tool not among its `tools`: `Refusal::Unavailable` with the core's
  fixed words, logged as a fault of the gateway's own. (The host was
  already held by `cx.outside`.)
- `Grant::services` goes. `Feature::services()` is the declared
  services of its outside list, in order, each once; the connect card
  and `oauth::turn_on_address` read that. A test pins each Google
  feature's list to today's, written before the change.
- `core/seams/google_drive.rs` keeps `DRIVE` (host, limits, services,
  no tools) and gains `OWNERS`: `DRIVE` with the one tool
  `get_file_metadata`. `google_sheets` and `google_slides` declare
  `OWNERS`; `google_docs` declares `Outside { tools: DRIVE_TOOLS, ..DRIVE }`.
  Each feature's `SERVICES` constant goes; the services sit on the
  `Outside` each client module already holds (the People API's on
  `google_contacts`' own).

### D6. The core's status action (FR-017, FR-018)

`core/grants.rs` gains `pub const STATUS: Action`: id `status`, a
read, `Surfaces::COMMAND`, its handler the core's. It answers
`{"client", "connected"}` and, where the feature declares tools,
`{"server", "missing"}`: `server` false when a server could not be
asked, `missing` the declared tools no server listed. Each feature
with a grant lists `grants::STATUS` among its actions; the six
`actions::status`, the five `client::missing` and `Cx::mcp_tools`'
public use go (`mcp_tools` becomes the core's own). The conformance
walk fails a feature with a grant whose `status` is not the core's.

### D7. The composed declaration (FR-020 to FR-024)

```rust
#[derive(Clone, Copy)]
pub struct Feature {
    pub id: &'static str,
    pub about: &'static Words,
    pub offers: Offers,          // actions, cards, settings, empties
    pub reaches: Reaches,        // outside, credentials, purposes, session
    pub keeps: Keeps,            // schema, searchable, searches, files, shelf, knows
    pub background: Background,  // deferred, runs, takes
    pub hooks: Hooks,
    pub test_only: bool,
    #[cfg(test)]
    pub seed: Option<&'static dyn Seed>,
}
```

Each part is `Clone + Copy` with a `const NONE`, as `Hooks` and
`Schema` already are, and `Feature::NONE` has an empty id and no
words. A feature is written:

```rust
pub static WEATHER: Feature = Feature {
    id: "weather",
    about: &Words::new("…"),
    offers: Offers { actions: &[…], cards: &[…], ..Offers::NONE },
    reaches: Reaches { outside: &[…], ..Reaches::NONE },
    ..Feature::NONE
};
```

`about` is a reference because struct-update syntax in a `static` is
refused for a type with a destructor (E0493), and `Words` has one (a
filled template owns its slots). With every field a reference, a
function pointer or a flag, `Feature` has none (research R4).

The core provides `Surfaces::TOOL`, `Surfaces::TOOL_AND_COMMAND`,
`Surfaces::COMMAND` and `Surfaces::CARD`, and one macro,
`asked!(prompt, done, repeat_safe, check)`, with a fifth argument for
a change that is listed (`InStep::Listed(&LISTING)`). It is a macro
beside `typed!` and `checked!`, where a `const fn` was planned: a
prompt's lists are written in place, and the compiler allows a list of
values with a destructor in place only in a literal of a `static`,
never in a call's arguments (E0493 again). A feature's own constant or
macro that equals one of them goes; one that differs (a chat-only tool,
mail's `tidy!`) stays.

The conformance walk already holds every id to `valid_feature_id`, so
an empty one fails it; the walk gains "its words for agents are not
empty".

### D8. The check that the core names no feature (FR-008)

In `crates/sesh-cli/tests/principles.rs`: `CHAT_APP_WORDS` loses
`"job"` and the two `core/runs/` files of `"schedule"` (the icon's
name stays); `layer_breaks` also flags a feature's id as an SQL
literal (`'job'`). Its planted cases gain one of each.
`IDENTITY_FORBIDDEN` and `BLOCK_CALLERS` are read again for the
identity block's new input (a line given by the caller).

### D9. Words (FR-006, FR-009)

No fixed text an agent or a person reads changes. `TAKEN`,
`ALREADY_MADE`, a list's words and `LATER_LINE` stay in the core. The
two that differed by kind move: "Your job" and "Your schedule" to each
feature's `Runs::called`; the identity block's two lines to
`Runs::turn`, word for word.

### D10. Documents (FR-025, FR-027)

- ADR 0108 (`docs/decisions/0108-…md`), task T002.
- `AGENTS.md`: the map's lines on runs, `core/takes.rs` and a
  feature's declaration; the hard rule on a Google feature's tools.
- `.claude/skills/create-feature/SKILL.md`: the declaration's parts.
- `docs/architecture/solutions-architecture.md`: where it says what
  starts a run or lists the declaration's fields. No component is
  added or renamed and nothing new talks to anything, so the diagram
  is unchanged.
- This spec's [contracts/](contracts/) hold the shapes; the contracts
  under `specs/037-features-and-core/` are history (ADR 0106) and are
  not edited.

### D11. Order of work and tests first

Four stories in the spec's order, each leaving the tree green:

1. **Story 1**: tighten the principles check (fails on main); give the
   core's test harness a second test feature that declares sittings,
   and move the kernel's, the gate's and the scheduler's tests of a
   job's run onto it with their expected values kept (they fail to
   build until the declaration exists); then the run model, then job,
   schedule, memory and browser.
2. **Story 2**: tests of `cx.runs()`'s guards and scope (fail: no such
   handle); then the handle, then job and schedule.
3. **Story 3**: pin each Google feature's services in a test (passes
   before and after); a test that an undeclared tool is refused
   (fails: no such rule); a conformance check that a feature with a
   grant offers the core's status (fails: none does); then the code.
4. **Story 4**: the parts, by a script over the 26 declarations, then
   the readers of each field. The printed features and schema are
   saved from main first and compared after.

The folder store branch is not touched; what it redoes is listed in
[research.md](research.md) R8.

## Project Structure

### Documentation (this feature)

```text
specs/113-features-group/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── declaration.md       # a feature's declaration, its parts, the common sets
│   ├── runs.md              # the run model, what a feature declares of its runs, cx.runs()
│   └── outside-tools.md     # Outside's tools and services, cx.mcp's rule, the status action
├── checklists/
└── tasks.md                 # /speckit-tasks
```

### Source Code (repository root)

```text
crates/sesh-gateway/src/
├── core/
│   ├── declare.rs               # Feature and its parts; Surfaces' and Change's common sets; InStep
│   ├── runs/{mod,source,scheduler,handle}.rs   # no kinds; Runs, Sittings, Script
│   ├── takes.rs                 # cx.runs(): RunsOf, Here, Record
│   ├── cx.rs                    # RunOf: started_by, work
│   ├── agents/{mod,mcp,observe,call}.rs        # the script budget and the sitting, from the declaration
│   ├── kernel/{mod,lists}.rs    # allowed, repeated, lists: from the declaration
│   ├── cards/{ask,mod,connect}.rs              # "Your …" from Runs::called; services from the outside list
│   ├── mcp_out.rs, grants.rs    # the declared-tool rule; STATUS
│   ├── seams/google_drive.rs    # OWNERS
│   ├── tables.rs                # runs: no source_kind
│   └── testing/{probe,conformance,handles,linked}.rs  # a second test feature (sittings); the new checks
└── features/*/mod.rs (+ job, schedule, memory, browser, google_* sources)
crates/sesh-core/src/{lib.rs,identity.rs}   # no job_* settings; Kind::Away
crates/sesh-cli/tests/principles.rs         # D8
crates/sesh-stub-llm/, crates/sesh-cli/src/eval/   # identity::Kind's callers
AGENTS.md, .claude/skills/create-feature/SKILL.md, docs/decisions/0108-*.md, docs/architecture/solutions-architecture.md
```

**Structure Decision**: no new module or crate. Each change lands in
the module that owns the thing today.

## Complexity Tracking

No violation to justify.
