<!--
Sync Impact Report
- Version: 4.1.0 → 4.2.0 (MINOR: a principle's wording follows a
  replaced component; a constraint names one more untrusted runtime;
  nothing is weakened).
- Modified: IV. Per-user isolation. The chat's user comes from the
  person's sign-in, which the gateway keeps, in place of Open WebUI's
  signed header (specs/123, ADR 0117). The rule is unchanged.
- Modified: Technology constraints, Languages. The chat app's page
  scripts run in the person's browser and hold no authority.
- Templates: no change.
- Checks: the negative isolation tests of every `/api` route
  (`core/relay/tests.rs`), the sign-in tests (`core/signin/tests.rs`).

Previous amendment
- Version: 4.0.2 → 4.1.0 (MINOR: a principle is added; nothing is
  weakened).
- Added: XI. sesh knows what it did (specs/105, ADR 0101). A change that
  reaches outside is recorded before it runs and settled after; a
  restart leaves it unknown and the agent is told; an agent's same call
  is held while its outcome is unknown; a job's step is proven only by
  what establishes it was done.
- Modified sections: none. Templates: no change.
- Checks: `an_outside_change_is_recorded_before_it_runs_and_settled_after`,
  `a_failed_commit_leaves_the_record_unknown`,
  `a_restart_turns_a_started_change_unknown_and_tells_its_agent_once`,
  `an_agents_call_like_an_unknown_one_is_held_for_a_day`
  (`core/kernel/tests.rs`); `a_do_step_whose_tool_doesnt_confirm_needs_a_look`
  (`features/job/proof.rs`).
- Follow-up: asking a provider whether an unknown change was made
  (reconcile), before sesh moves money.

Previous amendment
- Version: 4.0.1 → 4.0.2 (PATCH: wording only; no principle changes).
- Modified: I. The control plane is the only trusted zone. Model-written
  scripts and their executor exist for every agent unless the operator
  turns its scripts off (specs/099, ADR 0097), where before only for an
  agent the operator granted them; where they exist they are untrusted
  exactly as before. The owner may read this as more than wording (a
  default install now runs model-written code); the pull request asks.
- Added or removed sections: none. Templates: no change.
- Checks: `scripts_are_on_and_omitted_unless_turned_off`,
  `scripts_are_on_until_the_operator_turns_them_off`; `scripts_are_a_grant`
  and the compose tests unchanged (an executor and its network only for
  an agent with scripts).
- Follow-up: ADR 0044 d6's measurement on the reference Mac.

Previous amendment
- Version: 4.0.0 → 4.0.1 (PATCH: wording only; no principle changes).
- Modified: VII. Local-first. A person's documents at Google are named:
  text documents, spreadsheets and presentations, each through
  Google's hosted MCP server for it (ADR 0047, specs/045).
- Added or removed sections: none. Templates: no change.
- Checks: the component map's row "Google Sheets' MCP server", held by
  `features/google_sheets/client.rs` alone; `google_sheets`'s feature
  tests and its stack step.
- Follow-up: `google_slides` (ADR 0047 d1), its own spec.

Previous amendment
- Version: 3.0.0 → 4.0.0 (MAJOR: a named exception is widened).
- Modified: VII. Local-first. A person's Google contacts join their
  calendar, mail and documents, and are reached through Google's
  People API, the one REST API of Google's the gateway calls, because
  Google's hosted server for contacts cannot write (ADR 0046,
  specs/043).
- Added or removed sections: none. Templates: no change.
- Checks: the component map's row "Google's People API", held by
  `features/google_contacts/client.rs` alone; `google_contacts`'s
  feature tests and its stack step.
- Follow-up: ADR 0046 d3 (move to Google's server when it can write).

Previous amendment
- Version: 2.3.1 → 3.0.0 (MAJOR: a principle is weakened by a named
  exception).
- Modified: VII. Local-first. Google's hosted MCP servers for Calendar,
  Gmail, Drive and Docs, and its OAuth endpoints, are a named exception
  again, reached by the gateway alone on a person's own grant (ADR 0045,
  proposed; specs/039). It permits them; no code reaches them until
  specs/039.
- Added or removed sections: none. Templates: no change.
- Checks: unchanged in this amendment. The component map still lets no
  module hold Google's markers; specs/039's first task replaces that row
  with one per host, each held by one module, with `AGENTS.md`'s rule.
- Follow-up: specs/039 T001 (the component map, `AGENTS.md`, the
  `create-feature` skill).

Previous amendment
- Version: 2.3.0 → 2.3.1 (PATCH: wording only; no principle changes).
- Modified: I. The control plane is the only trusted zone. Model-written
  scripts and their executor exist only where the operator grants an
  agent scripts (specs/038, ADR 0044); where they exist they are
  untrusted exactly as before.
- Added or removed sections: none. Templates: no change.
- Checks: `scripts_are_a_grant` (a script, or a script's call, for an
  agent without the grant is refused and audited); the compose tests
  (an executor and its network only for a granted agent).
- Follow-up: none.

Previous amendment
- Version: 2.2.0 → 2.3.0 (MINOR: a principle's exception is removed and
  another principle's wording is made exact; nothing is weakened).
- Modified: III. Agents never see secrets. "Never through an agent or a
  chat" becomes "never through an agent or a model": since ADR 0039 a
  person may type a site login into a card the gateway shows in the
  chat. The card is the gateway's own page, the face of a one-time
  form; the value passes through no agent, no model and no chat
  message. VII. Local-first. Google's APIs are no longer a named
  exception: sesh reaches no Google service (specs/036, ADR 0042).
- Modified: Additional Constraints, pinned minimum versions: the list
  is `MINIMUM_VERSIONS` and the check is `sesh doctor`'s
  `minimum-versions` (specs/037), tested by `minimum_versions`'s and
  `doctor::minimum`'s unit tests.
- Added or removed sections: none. Templates: no change.
- Checks: the credential card's tests (the value is stored once and
  echoed nowhere); the component map's rule that nothing reaches an
  undeclared outside service.
- Follow-up: none.

Previous amendment
- Version: 2.1.0 → 2.2.0 (MINOR: a technology constraint is replaced,
  following an accepted ADR; no principle changes).
- Modified: Technology constraints, Languages. The agent runtime is the
  Agents SDK in workerd (feature 019, ADR 0027): JavaScript inside the
  untrusted runtime replaces the Python memory plugin inside the
  previous runtime (ADR 0012, superseded).
- Added or removed sections: none. Templates: no change.
- Checks: the runtime's unit tests (in its image build), its bundle
  guard, `scripts/npm-check.py`'s import check, `agent_stack`'s
  credential scan, and `make check`'s `no-old-runtime`.
- Follow-up: none.

Previous amendment
- Version: 2.0.0 → 2.1.0 (MINOR: a principle's meaning widened).
- Modified: V. Side effects need approval. A standing rule the person
  created, for a scope the action's connector declares, counts as their
  yes (feature 015, ADR 0023). Rules are made only by the person (their
  approval page or card) or the operator; uploads never take one; when
  rules can't be read, the call asks.
- Added or removed sections: none. Templates: no change.
- Checks: the policy unit tests (matching, precedence, the store down),
  gateway_stack's rule steps, every_change_has_a_policy_row.
- Follow-up: none.

Previous amendment
- Version: 1.4.1 → 2.0.0 (MAJOR: the product's scope changes).
- Modified: the Assistant mode, and IV. Per-user isolation. sesh has no
  shared Household agent and no shared accounts or data: every agent,
  account, memory, document and feed belongs to one user (feature 016,
  ADR 0022). The isolation principle is strengthened; the Household
  agent the scope described is removed.
- Added or removed sections: none. Templates: no change.
- Checks: agent_stack (a chat with another person's agent is refused
  before it reaches the runtime), isolation_stack, memory_stack.
- Follow-up: none.

Previous amendment
- Version: 1.4.0 → 1.4.1 (PATCH: wording only).
- Modified: V. Side effects need approval. "Pause for a human yes" becomes
  "wait for a human yes": since ADR 0007 nothing pauses; the side effect
  waits for the person's decision, and since ADR 0018 the gateway runs it
  on that decision (feature 012). The principle is unchanged.
- Added or removed sections: none. Templates: no change. Checks:
  unchanged (the approval tests of specs/004 and specs/012).
- Follow-up: none.

Previous amendment
- Version: 1.3.0 → 1.4.0 (MINOR: a technology constraint is replaced,
  following an accepted ADR; no principle changes).
- Modified: Technology constraints and the reference test tier. Untrusted
  web content no longer runs in sbx microVMs but in a hardened browser
  container per agent, driven by the gateway over CDP and online only
  through the gateway's egress proxy (feature 010, ADR 0013, which the
  household accepted on 2026-11-28). The browser controller no longer
  runs inside a sandbox; browser sessions are tested by the stack tier
  (`browser_stack`), not on the reference Mac.
- Added or removed sections: none.
- Templates: plan-template.md, spec-template.md and tasks-template.md
  need no change.
- Checks: browser_stack (the browser reaches the web only through the
  egress proxy and refuses home-network addresses).
- Follow-up: none.
-->
# sesh Constitution

sesh ("scribe") is a local-first agent platform for one household: AI
agents act on each user's behalf through a single trusted gateway, so no
agent ever holds a secret. It runs in two modes on one stack:

- **Assistant mode**: always-on agents for each household user, each
  agent belonging to one person, doing everyday tasks (email, calendar,
  browsing, documents, errands).
- **Operator mode**: the admin sets up and maintains sesh with the sesh
  admin CLI and Claude Code operator skills, which no agent can reach.

The design is described in the sesh Solutions Architecture,
`docs/architecture/solutions-architecture.md` (ADR 0001). These principles are binding on every spec, plan, task and
change. When a principle and a convenience conflict, the principle wins.

## Core Principles

### I. The control plane is the only trusted zone

The control plane (the gateway, the secret store, the approval channel,
the audit log) and the operator's host account are trusted. Everything
else is untrusted: every agent, the model's output, model-written
scripts **and the executor that runs them** (which exist only for an
agent with scripts: every agent unless the operator turns them off), and
all content an agent
reads (email, web pages, documents, other agents' requests). Authority
(scope, secrets, approvals, audit) is exercised only by the gateway,
whatever any other component reports. Isolation and approvals are
enforced in the control plane, never in prompts.

*Rationale*: any agent can be manipulated by content it reads at any
moment. The only boundary we can reason about is the one around the
control plane.

### II. One way out

Agents reach accounts, data, memory, documents and the browser only
through the gateway. Agents have no built-in terminal, file or web tools,
and no other network route to resources or the internet. Every allowance
is declared in operator configuration, scoped as narrowly as possible,
and inspectable.

*Rationale*: a single path is a path you can scope, approve and audit.

### III. Agents never see secrets

Credentials (OAuth tokens, API keys, site logins) live in the secret
store and are used by the gateway alone, in memory, never logged or
returned. Logins are filled into the browser by the gateway, never typed
by the model. New credentials reach the secret store through a one-time
form the person fills, never through an agent or a model.

*Rationale*: a secret the agent can read is a secret it can leak.

### IV. Per-user isolation

Each agent belongs to exactly one user, and can reach only that user's
accounts, memory, documents and skills. Nothing is shared between users:
there is no shared agent, account or data pool. Only that user may chat
with their agent or approve what it does. The gateway derives scope from
the agent's token, and the chat's user from the person's sign-in, which
the gateway keeps; the model never passes a user or scope.

*Rationale*: one manipulated agent must not reach another person's data.

### V. Side effects need approval

Purchases, sends, deletes, settings changes and first logins to a site
wait for a human yes: for the call, or as a standing rule that person
created for a scope the action's connector declares. The gateway writes
the approval text itself and delivers it on a channel no agent can use;
no agent can create, read or change a rule.

*Rationale*: the cost of a wrong action is bounded by a person who reads
exactly what will happen.

### VI. Agent-authored content never becomes trusted implicitly

Nothing an agent writes (skills, memory, notes, documents, downloads,
scripts) may widen what any agent can do, run in the control plane, or
enter this repository, except through a deliberate human step (review,
copy, approved pull request). Agent and household data live outside this
repository.

*Rationale*: self-learned skills and memories are instructions in
waiting; promoting them must be a human decision.

### VII. Local-first

All inference and household data stay on the home server. Exceptions are
named and minimal: search engines and feed publishers, reached only
through the search and feed services, weather and map services,
content-free push wake-ups, and a person's own Google calendar, mail,
documents (text documents, spreadsheets and presentations) and
contacts, reached only by the gateway on that person's grant: through Google's hosted MCP servers, and for contacts, which
Google's server cannot write, through its People API. No outbound
telemetry from sesh's own code.

*Rationale*: the household's data is the thing being protected.

### VIII. Adopt before build

sesh composes existing open-source components and builds only what no
project provides: the gateway, a few connectors, and glue. Each adopted
component is reached through exactly one module of sesh's code, so it can
be replaced. Features not needed by an accepted spec are not built.

*Rationale*: a small codebase is a small attack surface and a small
maintenance bill.

### IX. Swappable inference

Clients call model aliases (e.g. `agent-main`), never engines, so the
engine behind an alias can change without client changes. sesh works with
any inference server that speaks the OpenAI-compatible API and depends on
no particular engine (ADR 0005).

*Rationale*: local models and engines change faster than the platform.

### X. Every guarantee is executable

Each guarantee above has at least one automated check, including a
negative test for every isolation rule, and every phase ends with its
acceptance checks automated. A change that weakens or removes a check
must update this constitution in the same change.

*Rationale*: unverified guarantees decay.

### XI. sesh knows what it did

Before a change that reaches outside sesh runs, the gateway records
that it is about to make it, durably and apart from the change itself;
afterwards it records how it ended: made, not made, or unknown. Nothing
in between (a failed commit, a restart) may leave sesh believing a
change was not made when it may have been: an unknown outcome is said
so to whoever made the call, and the same call from an agent waits
until somebody has looked. A step of a job counts as done only on what
establishes it: the provider's answer, or, where the tool can't show
its effect, a look at the result. The record keeps what was done and
its evidence, never the call's content.

*Rationale*: an assistant that acts for a person must be able to say
what it did; a change made twice, or made and then denied, is the
worst thing it can do.

## Additional Constraints

- **Platform**: the reference server is a Mac on Apple Silicon (built on
  an M5 Max MacBook Pro; long-term on a Mac mini or Studio, 64 GB target,
  peak about 45–50 GB). The inference server is the operator's choice and
  may run on bare metal when it needs the GPU; everything sesh runs is in
  containers. Untrusted web content runs in a hardened browser container
  per agent, reachable only by the gateway and online only through the
  gateway's egress proxy (ADR 0013).
- **Languages**: code sesh writes for the **trusted plane** (the gateway,
  the admin CLI, shared types) is **Rust** (stable, toolchain pinned,
  `unsafe` forbidden). Code that runs **inside an untrusted runtime** uses
  what that runtime requires: the adopted Code Mode runtime and thin
  connector stubs (JavaScript) inside the script executor, the agent
  runtime's glue on the adopted Agents SDK (JavaScript, in workerd)
  inside each agent runtime, and only the gateway-served page scripts
  inside the browser, which the gateway drives over CDP (ADR 0002, ADR
  0004, ADR 0013, ADR 0027), and the chat app's page scripts, which run
  in the person's browser and hold no authority (ADR 0117). Minimal
  dependencies;
  anything heavier needs justification in a plan.
- **Repository boundaries**: this repository is the project monorepo:
  code, deployment templates, operator skills, specs and decisions. It
  holds no household data and no per-user or per-agent git repositories.
  Per-user and household repositories (agent skills, and any later
  per-user git integration) are separate, created by the admin CLI, and
  local to the server by default (ADR 0003).
- **No secrets in any repository**: `.env` holds only the secret store's
  bootstrap identity, injected at runtime.
- **Network**: all services listen on the container network or
  localhost; people reach sesh over Tailscale only.
- **Pinned minimum versions** for security-relevant components;
  `sesh doctor` refuses to run below them.

## Development Workflow

- Spec-driven: every feature goes through specify → clarify → plan →
  tasks → implement, under `specs/NNN-feature/`. The architecture's
  phases map to features.
- Every plan includes a **Constitution Check** that lists each principle
  and says whether the plan complies. Any exception is recorded with a
  justification in the plan's Complexity Tracking section.
- Test-first: a guarantee's check is written, and seen failing, before
  the code that provides it.
- Three test tiers:
  - **unit**: hermetic, with each adopted component faked at its module.
    Runs in CI.
  - **stack**: the Compose stack with a stub or small CPU model server in
    place of a real inference server; runs the isolation and approval
    negative tests. Runs in CI where containers are available.
  - **reference**: on the reference Mac, for what needs a real model
    (model quality).
- Decisions that change a principle, a component boundary, or the threat
  model are recorded as ADRs in `docs/decisions/`.

## Governance

This constitution supersedes other practices. Amendments require a pull
request that edits this file, explains the change, bumps the version, and
updates any affected checks and templates. Versioning:

- MAJOR: a principle is removed or weakened, or the product's scope
  changes.
- MINOR: a principle or constraint is added or materially expanded.
- PATCH: clarifications and wording.

All reviews check compliance with this constitution.

**Version**: 4.2.0 | **Ratified**: 2026-11-26 | **Last Amended**: 2026-12-27
