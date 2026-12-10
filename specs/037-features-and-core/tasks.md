---
description: "Task list for spec 037: features and a core"
---

# Tasks: Features and a core

**Input**: ADR 0043 (26 decisions), `vocabulary.md`,
`contracts/core.md` (the shape to build), `ledger.md` (when it is done).

## Start here

- This lands as **one pull request**, built toward the destination
  (ADR 0043 d21). Commits on the way need not pass. Old code and old
  tests are deleted as they are replaced, not kept working.
- **Done** means: every line of `ledger.md` names its check in the new
  suite, and the whole new suite passes (d22, d23).
- While building, run only the tier being built. Do not run the old
  stack suite. A push without a pull request runs only CI's quick
  `check`; open the pull request last.
- Test-first within the new suite: write the kernel, conformance or
  feature test, see it fail, then the code.
- `spec.md` and `plan.md` were written before d17 to d26 and before
  `contracts/core.md`. Where they disagree, the ADR and the contract
  win; bring them in line in Phase 8.
- Open questions and real gaps: `ledger/open.md`. Anything marked
  `needs the owner` waits for the owner; `implementer` items are yours.
- `gw/` is `crates/sesh-gateway/src/`.

## Phase 1: The ground

- [x] T001 `gw/core/` and `gw/features/mod.rs` (an empty `REGISTRY`),
  declared in `gw/lib.rs`. `AGENTS.md`: the two parts, the vocabulary,
  and "spec NNN" in place of "feature NNN" (that wording waits for
  T036).
- [x] T002 `make test-db`: the stack's pinned `pgvector` image on a
  local port; `core/testing`'s harness gives each test a fresh
  database with the schema applied. CI's `check` job gets a Postgres
  service. `make check` runs the kernel, conformance and feature tiers.
- [x] T003 `core/data` (contract §5): the pool, the transaction, `Rows`
  bound to an owner, forced row-level security. Tests: a statement
  with no owner clause sees only its owner's rows; a handler cannot
  open a transaction across owners.
- [x] T004 `core/declare.rs` (contract §2, §3): `Feature`, `Action`,
  `Effect`, `Change`, `Prompt`, `Surfaces`, `Words`, `Schema`.
  `sesh-gateway schema` prints the steps.

## Phase 2: The kernel, on the test feature

- [x] T005 `core/testing`'s test feature (contract §13).
- [x] T006 Kernel tests first, from the ledger's `kernel` lines for
  isolation, approvals, audit and secrets; then `kernel::act`
  (contract §4) with `Actor::Agent`, `Person`, `Operator`, `Core`.
- [x] T007 Gates and asks on the kernel: standing rules, the approval
  store, the hold, the stored call run on the answer.
- [x] T008 The agent's surface: the MCP tools and the executor's
  `/call` on the kernel, listing tools from `REGISTRY`.
- [x] T009 The conformance test (contract §13), walking `REGISTRY`.

## Phase 3: Runs, effects, cards, deferred work

- [x] T010 `core/runs` (contract §6): runs, the record, end states,
  the scheduler, posting; its tables defined fresh (d30).
- [x] T011 `core/effects` (contract §7): delivery in a chat's run and
  on a post; the core's words in a result; notices.
- [x] T012 `core/relay`: a chat starts a run; hooks' before-turn text;
  the runtime asks for "this turn's context" (`runtime/src/recall.js`
  loses its memory call).
- [x] T013 `core/cards` (contract §8): the generic routes, grants,
  `/state` and `/act` through the kernel. No alias for an old address (d30).
- [x] T014 `core/deferred` and the supervisor (contract §10); the
  admin route `sesh doctor` reads.
- [x] T015 `core/index`, `core/files` (contract §9), `core/commands`
  (contract §11) and the CLI's generic client.
- [x] T016 Runs started by an answer (d19).

## Phase 4: Memory, the proof of the shape

- [x] T017 `features/memory/`: its declaration, actions, store, card,
  before-turn hook and schema. Its feature-tier tests from the ledger.
  Delete `connectors/memory.rs`, `pages/memory.rs`,
  `pages/my_memories.rs`, `Gateway.memory`, `Gateway.remembered`,
  `relay::memory_embed`, the backfill job and `sesh-cli/src/memory.rs`.
- [x] T018 Review the contract against what memory needed; change the
  contract and the core before porting anything else.

## Phase 5: The other features

One at a time, each with its feature-tier tests and its old code
deleted: [x] T019 `library` · [x] T020 `files` · [x] T021 `news` (was `feeds`) ·
[x] T022 `docs` · [x] T023 `browser` (the first session) ·
[x] T024 `schedule` · [x] T025 `goal` (was `task`) ·
[x] T026 `web`, `wiki`, `weather`, `places` (were `search`, `geo`) ·
[x] T027 the test features (`testgate`, `testcred`).

- [x] T028 Delete what is left of `connectors/`, `pages/`, `calls.rs`,
  `relay.rs`'s feature code and the `Gateway` struct's feature fields;
  what nothing new replaces is ported or recorded in
  `ledger/checks.md`.

## Phase 6: Outside the gateway

- [x] T029 `sesh-stub-llm` becomes the fakes, one module per feature,
  named for the feature (d26).
- [x] T030 The eval suite: tasks named for features, the list of
  features from the gateway; the eval stack gets a Postgres.
- [x] T031 The CLI: per-feature modules, doctor checks and connector
  names deleted; `sesh up` applies the schema from the gateway.
- [x] T032 `crates/sesh-cli/tests/principles.rs`: the layer test for
  the end state (no core file names a feature; no feature names
  another outside its declared interface), and the component map on
  the new paths.

## Phase 7: The stack tier and the eval

- [x] T033 The stack tests the ledger's `stack` lines need, grouped so
  one stack start checks many; the old stack tests deleted. CI's
  matrix follows.
- [x] T034 The eval passes with the stub's `pass` script and fails
  with `fail`, as the ledger's `eval` lines say.

## Phase 8: Words, documents, upgrade

- [x] T035 Built as if fresh (d30): one schema taken from the
  declarations (`deploy/postgres/steps/` and `up::STEPS`'s history go),
  no alias or compatibility code anywhere, and no "was" or "since
  spec N" history in the living documents.
- [x] T036 `spec.md`, `plan.md`, `AGENTS.md`, the `create-card` skill
  (now "create a feature"), `docs/architecture/solutions-architecture.md`
  and the diagram, redrawn as a trust-zone view and a gateway view.
- [x] T038 `sesh doctor`'s minimum-versions check (d28): the list of
  pinned minimums and a refusal below them.
- [x] T039 Nothing of Google is left (d29): no recipient scope, no
  address-list field kind, no `mail.send` sample; `AGENTS.md`,
  `README.md` and the architecture document don't mention Google.
  Open WebUI's own switches and the icon font's source keep their
  upstream names.
- [x] T040 Follow-up (issue #110): an eval task that files a document
  by reference, `file-filed`: the fake chat app holds a PDF of the
  person's, the task expects `files.ref` then `docs.upload`, and the
  answer must paste none of the file (`pasted`). The stub plays it both
  ways; suite version 23.
- [x] T041 Follow-up (issue #110): the last names from before features.
  `ConnectorDescriptor` and `MethodDescriptor` are `OfferedFeature` and
  `OfferedAction` (`id`, `about`, `actions`; `about`, `input`, `asks`),
  the executor is sent `features` and calls back with `{feature, action,
  args}`, and a test stack's gateway is `SESH_GATEWAY_TEST_FEATURES=1`.
  No crate is renamed.
- [x] T037 The ledger: every line names its test. `make check`, the
  stack tier and the eval pass. Open the pull request.
