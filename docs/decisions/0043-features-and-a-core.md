# 0043. The gateway is features and a core

- **Status**: Accepted
- **Date**: 2026-12-04
- **Feature**: specs/037-features-and-core
- **Supersedes / Amends**: ADR 0019 (decisions 1 to 3: the `Connector` trait as the one shape), ADR 0041 (decision 2: a card's handlers and audit rows stay as they are)
- **Amended by**: ADR 0044 (decision 3: an agent's surface is one MCP tool per offered action; `search` and `describe` are gone and `execute` is a grant); ADR 0089 (decision 7: the `goal` feature is `job`; the run kinds are chat, schedule and job); ADR 0108 (decisions 1, 2 and 8: a run's kind is the feature that started it, and what differed by kind is declared; a declaration is made of parts); ADR 0109 (decision 7: a turn of any run is put together and seen through by `core/runs/turn/`, and every run ends in `core/runs/ending.rs`; the relay and the scheduler keep the chat app's side and a background run's rules); ADR 0110 (decisions 1, 2 and 10: the core, each feature and the list of features are crates of their own, `sesh-gateway-core`, `crates/features/<id>` and `sesh-features`; the compiler holds that a feature names no other; the test kit is behind a cargo feature); ADR 0112 (decision 8: an outside service a feature declares is one component at one address; there is no "any public host"); ADR 0119 (decision 12: a session is a record the core keeps, with an end; the screen seam gains `last`, `close` and `again`)

## Context

The gateway grew one spec at a time. ADR 0019 gave every connector one
shape, but only for an agent's tool call. Everything else a part of
sesh does reaches the rest by a private route:

- `calls.rs` runs every agent call through one path (resolve, gate,
  attempt row, execute, record). It also calls one feature by name:
  `task::already_made` before a call and `task::record_step` after it.
- The relay knows features by name: it builds the files block
  (`files_block`), counts memory changes on `Gateway.remembered` and
  adds the note (`memory_embed`), attaches handed-over files
  (`files_event`), and listens on the browser's own channel
  (`browser.in_use`) to add the live window. `relay/turns.rs` holds
  per-feature state: the tasks started, the memory card asked for, the
  credential cards.
- The runtime fetches memory itself before a turn
  (`runtime/src/recall.js` calls `memory.profile` and `memory.recall`).
- `main.rs` starts each background job by name (memory's backfill, the
  index's sweeper and worker, the files reader, the approvals sweep,
  the scheduler, retention), with no supervisor.
- `connectors/mod.rs` holds the reach to four outside services
  (SearXNG, Kiwix, Open-Meteo, Nominatim) for two connectors, `search`
  and `geo`, named for nothing a person would say.
- The `Gateway` struct has a field for each feature's store.
- Only an agent's call is audited by the call path. A card's handler
  and an operator's admin route audit by hand: handlers in fourteen
  files under `pages/` call a local `audit` helper about 36 times, and
  ten more modules build an audit `Entry` themselves (counted
  2026-12-04). Hand-written auditing has already failed once: spec
  035's inventory found a card's decline (the Google card's, since
  removed) acting before its audit row and ignoring the result.

The same thing is written three times where it has three surfaces:
forgetting a memory is `memory.forget` for the agent, a handler in
`pages/my_memories.rs` for the person and one in `pages/memory.rs` for
`sesh memory forget`, each with its own audit line.

The words drifted too. "Feature" means a numbered spec in `AGENTS.md`
and the constitution, and a part of the product everywhere else.

This decision touches every component boundary inside the gateway. It
changes no principle and nothing outside the gateway's own code.

## Decision

The vocabulary is in `specs/037-features-and-core/vocabulary.md`; the
terms below are used as defined there.

1. **Two parts.** The gateway's code has two top-level parts: **the
   core** and **features**. The core names no feature. A feature
   reaches another only through that feature's declared interface.
2. **A feature is one folder with one declaration,** named for what it
   does, not for the service behind it. Its tools carry its name. There
   is no kind of feature: what one is follows from what it declares
   (its tables, the outside services it reaches, its credentials). No
   feature is privileged: memory is a feature that happens to live in
   sesh's codebase, and an agent reaches it through the same wiring as
   any other. The test: a feature is removed by deleting its folder and
   its registry line in the gateway, plus its same-named fake and eval
   task. No list and no core code names it; another feature may use it
   only through its declared interface.
3. **Three surfaces, one per audience.** **Tools** for the agent:
   exactly what the Code Mode MCP exposes to scripts. **Cards** for the
   person: a person's full page is the same card in a larger shell, not
   a separate thing. **Commands** for the operator: `sesh <feature>
   <action>`, served by one generic client that asks the gateway what a
   feature's commands are; the CLI holds no code for any one feature,
   and the admin route is only how a command reaches the gateway. Any
   feature may have any surface.
4. **Actions are declared once.** Each read or change a feature offers
   is one action with one handler, reachable from any surface and
   always run by the kernel.
5. **The kernel is its own unit,** not a set of policies a feature
   applies to itself. It runs every action from every surface: it
   authorises the actor, derives the owner, gates, audits before a
   change, executes and records. What differs by actor:
   - an agent's change may need the person's approval;
   - a gate applies only to an agent's change. A card's button is
     either the person's answer to an ask or the person acting; when
     the person acts, no gate applies and the audit always does. No
     button is an approval of something else (ADR 0042, decision 3,
     holds by design);
   - the operator needs the admin token.

   The kernel owns the privileged things (the database, the audit log,
   the secret store, outbound requests, the approval channel, the model
   channel) and hands a feature only narrowed handles.
6. **Hooks are a closed list the kernel owns.** A feature may attach to
   these moments and no others, each with a fixed contract:
   - **before a turn**: returns bounded text, marked untrusted under
     the gateway's header;
   - **before a call**: returns only "carry on" or "already done",
     never changed arguments;
   - **after a call**: effects only;
   - **session start**: effects only;
   - **after a turn**: effects only;
   - **housekeeping**, on a timer.

   Hooks replace the private routes listed in the context.
7. **A run is the one unit of agent work.** A run is one request to
   the agent from start to finish: who it is for, what started it, what
   it called and how it ended. Three things start a run:
   - a **chat**, when the person sends a message (the chat relay);
   - a **schedule**, when the clock says so;
   - a **goal**, an errand that takes several runs: it holds what
     remains and starts the next run until it is done.

   The core owns runs: starting them, one background run at a time and
   never during a chat's run, their record, their end states, waiting
   on a person, and posting a result. A run's record is the core's:
   each call with its outcome, kept for the owner's activity and never
   for the audit log. The check that a goal already made a change reads
   that record, in the core. The **scheduler** is the part of the core
   that starts the runs no message starts; it is a peer of the chat
   relay. `schedule` and `goal` are ordinary features: their tools,
   cards and commands, and the tables of schedules and goals.

   Today's words map onto these: a chat turn, a scheduled run, a check
   of a watched page and a long task's piece are each a run; a step is
   an entry in a run's record; the `tasks` table holds runs and
   `long_tasks` holds goals. The `task` tools become `goal`.
8. **The core owns exactly the things a feature declares into.** That
   is the test for what belongs in it; a thing only one feature uses
   stays in that feature. The core is:
   - the kernel (actions) and runs, with the scheduler and the chat
     relay;
   - the card model, with grants and delivery (a feature declares its
     cards);
   - the index (a feature declares what it makes searchable). `library`
     is a small feature: the tools and commands that search it;
   - file references (a feature declares the files it can provide): the
     ids, their owner and agent, their expiry, and asking the feature
     that issued one for its bytes. The core names no source;
   - hooks and deferred work (a feature declares them; the core calls
     and supervises them);
   - the gateway's ports and the shared seams.
9. **A seam is a rule, not a folder.** A feature's own seam lives in
   its folder. A seam the core or several features use (Postgres,
   Infisical, ntfy, the model router, Open WebUI, the executor) lives
   in the core. Constitution VIII is unchanged: one module per adopted
   component.
10. **No list names the features twice.** Every table that lists
    features today (`CONNECTOR_NAMES`, `CONFIRMS`, `APPROVAL_DISPLAY`,
    the approval `WORDS`, the relay's `LINES`, the framed prefixes, the
    card kinds and fixtures, the index's kinds, the `Gateway` struct's
    fields, the jobs started in `main.rs`) is derived from the
    declarations. What each table guarded is kept by types (a word on a
    card or an approval can only be fixed text), and a test prints
    every feature's words in one place for review.
11. **A call produces two things.** A **result** for the agent: data,
    plus the gateway's own fixed words about what sesh did on the side.
    **Effects** for the person, which the agent causes but never
    authors, sees or addresses. An effect either **informs** (show a
    card, add a note, attach a file, notify) and never blocks, or
    **asks** (approve a change, provide a login, make a choice) and
    makes the work wait until the person answers or the ask expires.
    ADR 0041's decision 1 stands: a show method's result carries the
    summary; the card itself is the effect.
12. **A session** is something a feature opens that outlives a call and
    carries its own surface. The browser is the first.
13. **A notice** is news the agent is given in its next result, in the
    gateway's words: an ask's outcome, or the person acting in a
    session. When the person takes over the browser, the agent is told
    that they did, never what they did. A change the person makes on a
    card is not a notice; the agent sees the new state when it next
    reads.
14. **Search and geo become four features,** each with its own seam and
    tools named after it: web search, Wikipedia (Kiwix), weather and
    places. Their names are `web`, `wiki`, `weather` and `places`.
    They are four independent features that happen to share a pattern
    (a feature that reaches one outside service). Nothing groups them:
    no shared name, no "search" interface over them, no common module
    beyond what the core gives every feature.
15. **Mail and calendar, when they return** (ADR 0042), are features of
    this shape.
16. **"Feature NNN" becomes "spec NNN"** in `AGENTS.md` and the
    constitution's workflow: a feature is the code unit, a spec is a
    numbered change. This is a wording change to make, not one made
    here.

17. **One transaction per action.** The kernel opens it and hands the
    feature a handle bound to the owner it derived; a feature holds no
    unscoped connection. Each store is written once, against Postgres,
    and the in-memory twins (the `Postgres | Memory` enums) go. No ORM:
    `tokio-postgres`, with a pool and rows read by column name. (Today
    `db.rs` holds one connection behind a lock.)
18. **Deferred work is the core's to run.** A feature declares a kind
    of deferred work (embed a passage, read a file) and its handler. An
    action adds an item in its own transaction; the item names the
    thing by kind and id and never holds content. The core runs it,
    with retries and a limit per kind on how many run at once. One
    supervisor starts every background job, restarts one that dies and
    reports each to `sesh doctor`.
19. **An ask a run didn't see answered starts a run when it is.** The
    call holds briefly; unanswered, it tells the agent the person is
    being asked and the run ends waiting. When the person approves or
    provides, the core runs the stored call and starts one follow-up
    run, begun by the same thing that began the first, carrying the
    notice and told what the earlier run did from its record:
    - a chat's follow-up posts in that chat;
    - a schedule's follow-up finishes that run's work and posts its
      result, unless a later run of the same schedule has started
      since: then nothing is started, and that later run's successor
      is told of the outcome;
    - a goal's follow-up is its next run.

    A declined or expired ask starts nothing; its notice waits for the
    next run. So four things start a run: a chat, a schedule, a goal
    and an answer.
20. **An informing effect is never a reason to refuse.** A call that
    shows a card succeeds wherever it is made and returns its result.
    In a background run the card rides on the message the core posts
    with the run's result, as a handed-over file does; if the run posts
    nothing, the card is dropped. The agent is told which. A card keeps
    its own grant's lifetime; the schedules card keeps its long one.
21. **It lands as one change, built toward the destination.** The core
    is built first, with a test feature; features are then ported onto
    it and the old code deleted as each lands. Commits on the way need
    not pass. A test is kept, rewritten or dropped by the new strategy,
    not because it passes today.
22. **A ledger of guarantees decides when it is done.** Every guarantee
    sesh makes (the constitution's, the ADRs', and those today's tests
    check) is a line in `specs/037-features-and-core/ledger.md`. The
    change is complete when each line names its check in the new
    suite. No guarantee is dropped without the constitution saying so
    (principle X).
23. **The tests follow the architecture.** Five tiers:
    - **kernel**: the path itself, on a test feature with a real
      Postgres (scoping, gates by actor, audit before a change, the
      transaction);
    - **conformance**: generated from every feature's declaration (each
      action from each surface refuses another owner, audits a change,
      leaks no content);
    - **feature**: a feature's own logic, its outside service faked;
    - **whole stack**: only what a stack can prove (network and service
      isolation, secret rotation, backup and restore, one chat end to
      end through Open WebUI);
    - **eval**: the model-facing behaviour and the injection tasks.

    While the change is in flight only the tier being built is run, and
    CI's stack jobs run on request; the whole new suite runs before the
    merge.

    The tiers serve three aims, in this order when they pull apart:
    complete (every ledger line has its check), quick (wall time, for
    one test and for the whole suite) and easy to use (one command, no
    hidden setup). A tier may be reshaped, split or merged for them,
    and an existing test is rewritten to fit rather than preserved. No
    test passes by doing nothing: one that needs something that is not
    there fails, or is not built. The gateway's real-browser test,
    which today returns at once unless a variable is set, runs in CI by
    default in whatever form the browser feature's tests take.

24. **The owner is enforced by Postgres.** Every feature table has an
    `owner` column and forced row-level security with one policy the
    core writes; the kernel sets the owner when it opens an action's
    transaction. A statement that forgets its owner still sees one
    owner's rows. Only the core may open a transaction across owners,
    on a database login of its own (ADR 0082).
25. **A feature's declaration carries its schema.** `sesh up` still
    applies it, as the database's superuser, but takes the steps from
    the gateway image (`sesh-gateway schema`); the CLI holds no
    feature's SQL, tables or names. The CLI and the eval learn the
    list of features from the gateway.
26. **Everything of a feature carries its name.** Its fake, its eval
    task and its command are named for the feature: `sesh news`, not
    `sesh feed`; `sesh library`, not `sesh search`.

27. **Feeds are `news`.** The feature, its tools and its command are
    named `news` (`news.latest`, `sesh news`), not `feeds`.
28. **`sesh doctor` checks pinned minimum versions** of the
    security-relevant components and refuses below them, as the
    constitution has promised without a check.
29. **Nothing of Google is carried into the new code.** The recipient
    scope of standing rules, the address-list fields and the samples
    that say `mail.send` existed for mail; they are not rebuilt. They
    return, if at all, with a mail feature. The living documents no
    longer mention Google; earlier specs and ADRs stay as history.

30. **It is built as if fresh.** Only fresh installs exist, so there
    is no data to carry and nothing to stay compatible with. No
    migration, no renaming schema step, no alias for an old card
    address, tool, command, table or settings name, and no tolerance
    for an older `agents.toml` or `sesh.toml`. The gateway's schema is
    one fresh definition taken from the features' declarations. The
    living documents describe what sesh is, not how it got here;
    earlier specs and ADRs stay as history and are not kept in step.

31. **An ask's notification is not held for quiet hours.** A person's
    quiet hours hold every other notification but the results of a
    schedule they let notify them then (a choice only they make, with
    their yes or on its card); one that says an agent is waiting for an
    answer is sent at once, so that an ask cannot expire unanswered
    while it waits to be announced.

32. **A test stack's gateway has a chat route for the eval; a
    household's has none.** `POST /admin/test/chat` (`{agent, message}`)
    starts a chat's run for an agent as the chat relay starts one, audits
    it as the operator's, and returns the run and the context the relay
    would put before the turn; `POST /admin/test/chat/end` (`{agent,
    run}`) ends that run as the relay ends one. The eval's harness plays
    the chat app and the runtime, so without them a task's calls would
    belong to no chat's run: actions that work only in the owner's chat
    turn (`memory.show`, `goal.start`) would refuse, and the before-a-turn
    hooks (the profile, recalled memory, the files block) would never
    reach the model being measured. The routes exist only when the
    gateway's `Settings::test_stack` is on, which only
    `SESH_GATEWAY_TEST_FEATURES=1` sets: stub mode's relaxation of that
    name (`TEST_RELAXATIONS`, `deploy/compose.relax.yaml`) and the eval's
    own project. A household's gateway answers 404 to both, after the
    admin token is checked, and starts no run: a chat's run grants an
    agent its owner's chat-turn actions, which on a household only the
    owner's own message through Open WebUI may do (L-ISO-024). Proved by
    `commands.rs::tests::only_a_test_stacks_admin_starts_a_chat_with_the_context_and_ends_it`
    (kernel) and `strict_stack` (a strict stack's gateway answers 404
    and records no such run); ledger L-ISO-090.

33. **A pull request rotates one secret per way of applying a value.**
    Each rotation recreates its readers (7 to 45 s), and all of them
    made a third of the stack tier's time. On a pull request, and by
    default locally, each stack group rotates the first secret its list
    names for each way a new value is applied (`secrets::Apply`, shown
    as `apply` by `sesh secret list --json`), chosen at run time from
    the table, so a way the table gains is rotated without a list to
    update. Pushes to main and manual runs rotate every secret
    (`SESH_STACK_ROTATIONS=all`, read only by the stack tests'
    `all_rotations`). Every rotatable secret stays in some group's full
    set (`every_rotatable_secret_is_rotated_in_the_full_set`); ledger
    L-OPS-022.

34. **The eval's own proof runs through a router of its own, in a
    group of its own.** With `SESH_EVAL_ROUTER=own`, which `sesh eval`
    accepts only in stub mode, the eval's project adds LiteLLM
    (`deploy/eval/compose.router.yaml`) between the harness and the
    eval gateway's model channel on one side and the stub on the other.
    Its config is `sesh up`'s `litellm.yaml` (`render::litellm_config`)
    and its two keys are made by `up::eval_router_keys`, as `sesh up`
    makes `EVAL_ROUTER_KEY` and `GATEWAY_ROUTER_KEY`, with the same
    aliases; every value is new each run and only in the project's
    environment. So the suite's proof (each task passes against the
    passing script and fails against the failing one for its own
    reason, two runs alike, an interrupt, the saved files) needs no
    household stack: `eval_stack` and `eval_failing_stack` run it in CI
    jobs beside the other groups. `strict_ports_stack` keeps one run
    through the household's router, the operator's path, for what only
    a stack beside it proves (the eval leaves its agents and audit log
    as they were, L-ISO-087).

35. **A stack group is kept short; a long one is split.** A pull
    request's wall time is its images job (about 2.5 minutes, which
    every stack job waits for) plus its slowest group, and a group pays
    its runner's setup (about 3 minutes) and a start (about 1.5) before
    its steps. Runner minutes matter less than wall time, so a
    configuration whose steps run past about five minutes is split at
    a seam into groups that each start it, side by side in CI:
    `household_stack` and `household_work_stack`, `strict_stack` and
    `strict_ports_stack`, `lifecycle_stack`, `secret_store_stack` and
    `restore_stack`, `inference_stack` and `inference_rotations_stack`,
    `eval_stack` and `eval_failing_stack`. A split moves steps, never
    drops one: each group checks that its start is the configuration
    it names (the strict ones, that no relaxation is in effect) and
    that nothing it printed holds a secret. The account runs at most
    20 jobs at once, so the groups stay at most 12
    (`the_stack_jobs_are_the_groups`). Each stage's time is printed in
    the job's summary on every run (`SESH_STACK_STEPS`), so a split is
    read from a run, not guessed. A manual run on a branch
    (`workflow_dispatch`) rotates every secret, as main does, without
    slowing the pull request's own run.

The shapes these decisions take in code are in
`specs/037-features-and-core/contracts/core.md`.

## Alternatives

- **Keep ADR 0019's trait and add surfaces to it.** The trait describes
  a tool call. Cards and commands would stay hand-written beside it,
  and the private routes would remain.
- **Policies a feature applies to itself** (a helper for auditing, a
  helper for the owner). This is today's card and admin code. A
  forgotten call weakens the gateway without failing a test.
- **Keep privileged built-ins** (memory, files, schedules) in the core.
  Each would keep its private route, and every new one would argue for
  the same.
- **One crate per feature now.** The modules are cyclic today; the
  split would freeze the wrong edges.
- **Keep `search` and `geo`.** They are named for a grouping, and one
  module holds four services' reach.

## Consequences

- A new feature is a folder, a declaration and a registry line. A new
  surface for an existing action is a line in the declaration, not a
  second handler.
- Every change, from any surface, has its audit row written by the same
  code. The checks that today hold for agent calls
  (`every_method_declares_its_effect`, `every_change_has_a_policy_row`)
  can hold for cards and commands.
- The relay, the call path and `main.rs` stop naming features. The
  runtime stops calling memory by name before a turn; the gateway adds
  what the before-a-turn hooks return.
- Tool names change for search and geo. Agents' connector lists,
  `sesh_core::CONNECTOR_NAMES` and the eval suite follow; each new
  feature needs its own adversarial task.
- The principles test gains a layer check. The component map's entry
  for SearXNG, Kiwix, Open-Meteo and Nominatim becomes four.
- The work is long and lands in small steps. Until it is done, both
  shapes exist, and the layer test's list says how far it has come.
- The trust boundary doesn't move. Features run in the trusted plane,
  in Rust, as today; the narrowed handles limit mistakes, not an
  attacker.
- Follow-ups, each out of scope here: the CI and test-tier changes; the
  architecture diagram's redraw; renaming the other crates.
