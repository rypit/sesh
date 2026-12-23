# 0108. A run belongs to the feature that started it; a tool server's tools are declared; a declaration is made of parts

- **Status**: Proposed
- **Date**: 2026-12-23
- **Feature**: specs/113-features-group
- **Supersedes / Amends**: amends ADR 0043 (d7: the core has no kinds of
  run named for a job or a schedule; d10: a feature's declaration is
  made of parts), ADR 0089 (d6: what a feature that takes long work
  asks the core) and ADR 0045 (d5, d6: a tool server's tools are part
  of what a feature declares, and a grant carries no list of services)

## Context

The architecture review of main at 5334c8f (2026-12-23) ranked ten
candidates. Three are about how a feature and the core meet:

- **3.** ADR 0043 d7 gave the core's run model three kinds: a chat's, a
  schedule's and a job's. The core branched on them in sixteen places
  and held either word as a literal in nine queries; the check that
  the core names no feature excused both words in `core/runs/` as "the
  core's own vocabulary". The thirteen methods a feature used to ask
  about runs were named for a job (nine, for a feature that takes
  work) or for "work" (four, for a feature with runs). A third feature
  that starts runs would have added a kind to every branch.
- **7.** Each Google feature held the list of the tools it calls on
  Google's hosted server in its own module, enforced nowhere, a second
  hand-written list of what a person must turn on (Drive's ids copied
  into three), and its own copy of a `status` command and of the code
  that compares its tools with what the server lists.
- **10.** A declaration had twenty-two fields and every feature wrote
  all of them; five features carried the same macro for a change that
  always asks, and most the same constants for where an action is
  offered.

The owner settled the shape on 2026-12-23 and asked for one spec and
one pull request, ahead of the folder store.

## Decision

1. **A run's kind is the feature that started it.** `runs.feature`,
   which the scheduler already used to find a run's source, is the
   kind; a chat's run has none, and an answer's run holds what the run
   it follows held. `runs.source_kind`, `SourceKind`, `Background` and
   `StartedBy::{Schedule, Job}` go. No query holds a feature's id as a
   literal. A run's audit row keeps the words `job` and `schedule`:
   they are those features' ids.
2. **What differed by kind is declared beside the source.** A feature
   that starts runs declares `Runs`: its source; the words an ask's
   card uses for one of its things; the identity block's line for one
   of its runs; whether every run for one id is a sitting of the same
   piece of work; and whether an answer's follow-up is dropped once a
   later run for the same id has started. Sittings mean, in the core:
   a change an earlier sitting made is answered as already made, one
   status covers them all, a follow-up carries no record, what features
   keep "under" a run is shared, and no sitting is offered the
   hand-over. A feature with sittings may further declare a script's
   own budget (as two of its own settings), that its source is asked
   before each call, and that a listing change is listed. The core
   branches on these and on nothing else.
3. **A job's script budget is the job feature's setting.**
   `[gateway.features.job] script_secs` and `script_calls`, with the
   bounds and defaults `gateway.job_deadline_secs` and
   `gateway.job_max_calls` had; those two keys go, with no alias (ADR
   0043 d30).
4. **A change's standing in a held run is `InStep`.** The four values
   of `InJob` under a name that is no feature's.
5. **One handle for a feature's questions about runs.** `cx.runs()`,
   refused to a feature that declares neither runs nor a hand-over,
   with seven questions: the run a call is in, the record of the runs
   the feature started for one of its ids, taking the current run
   over, a tool of an agent's own as a plan may name it, and, of work
   its runs handed over, whether it is unfinished, whether saved work
   of a name exists, and beginning it. Each reads the asking feature's
   own runs and its owner's rows; the run that work was taken from is
   read only by a feature that takes work.
6. **A tool server's tools, and an authority's services, are part of
   what a feature declares it reaches.** `Outside` gains `tools` and
   `services`. `cx.mcp` refuses a tool the feature did not declare for
   that server, before the grant's token is read. The connect card's
   list of what to turn on is read from the feature's declared
   services; a grant carries none. The Drive seam gives each feature
   that uses it Drive's host with only that feature's tools.
7. **The core answers the status of a grant.** One action of the
   core's, which every feature with a grant offers under its own name
   (`sesh <feature> status <owner>`): whether the client is stored,
   whether the person connected, and, where the feature declares
   tools, which of them no server lists. The conformance walk fails a
   feature with a grant that does not offer it.
8. **A declaration is its id, its words and four parts.** What it
   offers (actions, cards, settings, when a read holds nothing), what
   it reaches (outside services, credentials, model purposes, its
   session), what it keeps (tables, the index, files, the person's
   stored files, the contacts it answers for) and what it does in the
   background (deferred work, runs, what it takes over), with its
   hooks. Each part has an empty value and a feature is written with
   struct-update syntax over them, naming only what it sets. The core
   provides the common places an action is offered and the change that
   always asks.
9. **The words stay.** Nothing an agent or a person reads changes. The
   two texts that differed by kind (an ask's card's "Your job" or "Your
   schedule"; the identity block's line for the run) are the features'
   own, word for word. The core's fixed words that speak of a job
   where it branches on nothing stay in the core.

## Alternatives considered

- **Keep a kind beside the feature** (the feature's id in
  `source_kind`, or a stored shape such as "alone" or "sittings"). Two
  values that must agree; a stored shape would freeze on old rows what
  the code declares.
- **One flag for each of the sixteen branches.** A feature could then
  declare a shared status without the guard against a change made
  twice. Eight of the branches are one idea and are declared once.
- **Methods on the source, answered at run time.** `allows` is one,
  and the kernel must open a transaction to ask; a declared flag lets
  a schedule's run skip the question, as it does today.
- **Move every fixed word that says "job" into the job feature.** It
  would change no behaviour and widen the declaration for words the
  core says only where a feature declared the thing.
- **The kernel adds the status action to every feature with a grant.**
  Twenty-nine places read a feature's actions; an action present in
  some of them and not written in the declaration is the kind of
  special case this change removes. Each feature lists the core's
  action, and the walk checks none forgets.
- **One command of the core's for every grant** (`sesh grants status`).
  It changes what the operator types and what the stack tests run, for
  nothing.
- **A builder, or traits, for the declaration.** A `const fn` builder
  cannot take an action list written in place (the list would be a
  temporary); traits would turn data the core reads in many places
  into code. Struct update over a `NONE` constant is what `Hooks` and
  `Schema` already do. It needs every field of `Feature` to be free of
  a destructor, so `about` is a reference to its `Words`.

## Consequences

- Deleting `features/job/` or `features/schedule/`, with its registry
  line, leaves nothing of it in the core's run model, and the check
  that the core names no feature holds that without an exception.
- A new feature that starts runs declares how they stand and gets the
  same questions; the core gains nothing.
- A feature whose code calls a tool it did not declare fails at its
  first call, in its own tests, not at Google.
- The operator's settings file loses two keys and the job feature
  gains two. A file that still holds the old keys is refused at start,
  as any unknown key is.
- The docs feature's status answers `server` where it answered
  `servers`.
- Every declaration is rewritten once. A branch that adds a field to
  every declaration (the folder store's) adds it to a part instead.
- The core's tests need a second test feature, one that declares
  sittings, where one test feature made runs of either kind.
- Two features that both declare a hand-over are still not supported:
  the gate's lines name one tool.
