# Implementation Plan: sesh knows what it did

**Branch**: `claude/project-thread-tpa8mp` | **Date**: 2026-12-21 | **Spec**: [spec.md](spec.md) | **ADR**: 0101

**Input**: Feature specification from `specs/105-sesh-knows-what-it-did/spec.md`

## Summary

The core keeps an operation record for every change that reaches
outside sesh, written and committed before the handler runs and settled
after it; a restart turns what was in flight into unknown and tells the
agent; an agent's identical call is held while its outcome is unknown.
A change's outcome can carry the provider's id, kept on the record and
the run's entry. A job's `do` step whose tool doesn't confirm is proven
only once the agent looked at the result. The constitution gains
principle XI.

## Technical Context

**Language/Version**: Rust (stable, `#![forbid(unsafe_code)]`).
**Primary Dependencies**: tokio, tokio-postgres (gateway).
**Storage**: Postgres: a new `operations` table (owner column, forced row-level security); `run_entries` gains `made`.
**Testing**: `cargo test` (kernel, runs, job, features), the conformance walk, CI stack groups.
**Target Platform**: the household Mac (Docker Desktop); CI on Linux.
**Project Type**: the gateway (web service).
**Performance Goals**: one extra short transaction per outside change; no extra transaction for a local change.
**Constraints**: the record holds no call content; the audit log stays write-only to the gateway; build as if fresh (no migration).
**Scale/Scope**: one household, a few agents.

## Constitution Check

- **I. Control plane trusted**: the record is the core's; no feature writes it. PASS.
- **IV. Per-user isolation**: the table has an owner column under forced row-level security, and the conformance walk covers it. PASS.
- **V. Side effects need approval**: unchanged; the hold only refuses more, and never the person. PASS.
- **VI. Content is data**: the record keeps a digest, never arguments; the provider's id is kept bounded and is never an instruction. PASS.
- **X. Every guarantee is executable**: XI's checks are tests named in the constitution. PASS.
- **New XI**: added here (MINOR, 4.0.2 to 4.1.0).

## Decisions

### D1. The operation record (FR-001 to FR-003, FR-008)

- `core/operations.rs`: `start`, `settle`, `recover`, `held`, `take_unknown`; the table in `core/tables.rs`: `id, owner, agent, run, feature, action, digest, state (started|done|failed|unknown), made, started_at, ended_at, told`.
- `Kernel::handler`: for `Does::Change` of a feature that `reaches_outside`, `operations::start` in its own committed transaction before the handler's transaction; the database down means the change doesn't run (503, as for the audit row). After: `done` with `made` once committed; `failed` on a refusal or a waiting outcome (asked to connect or confirm); `unknown` when the commit failed (the caller is told then, so `told` is set).
- `Kernel::recover` turns `started` into `unknown` (`told` false). `Kernel::notices` takes an agent's untold unknowns once, with the core's words `UNKNOWN_OPERATION`.
- `prune_runs` deletes ended records older than `runs_keep_days`.

### D2. The hold (FR-004)

- `Kernel::path`, for an agent's change that reaches outside, after the chat-only and job checks and before `repeated`: `operations::held(owner, feature, action, digest, now - unknown_hold_secs)`; held → `Stop` 409 with `HELD_UNKNOWN`, audited, nobody asked. A new setting `unknown_hold_secs` (default 86400).

### D3. The provider's evidence (FR-005)

- `Outcome.made: Option<String>` with `Outcome::made_as(id)`; bounded to 200 characters.
- `Rec` carries `made`; `run_entries.made` is written with the entry. `operations.made` with the settle.
- Handlers: `google_mail` draft and send (message id), `google_calendar` add and change (event id), `google_contacts` add and change (resource id), `google_docs` create (document id), `docs` upload (Paperless id, when filed).

### D4. A `do` step proven by a look (FR-006)

- `Made` gains `confirms` (from `run_entries.confirms`). `proof::made` takes the job's calls too: when none of the tool's done entries confirms, it needs a read after the tool's last change call, in the step's runs, that brought something new (`new_at`); otherwise `Why::NotLooked` ("the change was made but nobody looked at the result").
- `Proof::Do` gains `looked: bool`.
- The `resume` path uses the same rule; a step not proven there runs again.

### D6. A page's evidence (FR-009, FR-010)

- `features/browser/evidence.rs`: `of(snapshot) -> Option<String>` reads the page a browser action returns (`url`, `title`, `text`): a number after an order, confirmation, booking or reference label (4 to 40 letters, digits and dashes); a status in the gateway's words from fixed English lists ("went through", "failed"); the page's host and title. `finish` puts it on the outcome as `made`; the kernel keeps `made` only for a change.
- `features/job/page.rs`: a `do` step's page, under the step's words, adds `DO_LINE`: "When the change is made, say in your reply what shows it: an order or confirmation number, or whether a payment went through. If the page offers a receipt to download, download it." A receipt downloaded is kept as a file already (the browser's downloads); the evidence then starts "a file was kept".

### D5. Principle XI (FR-007)

- `.specify/memory/constitution.md`: XI. sesh knows what it did, with its rationale and the tests that check it; Sync Impact Report; 4.1.0.

## Project Structure

### Documentation (this feature)

```text
specs/105-sesh-knows-what-it-did/
├── spec.md
├── plan.md
├── checklists/requirements.md
├── checklists/record.md
└── tasks.md
```

### Source Code (repository root)

```text
crates/sesh-gateway/src/core/operations.rs           # D1, D2 (new)
crates/sesh-gateway/src/core/tables.rs               # D1, D3
crates/sesh-gateway/src/core/kernel/mod.rs           # D1, D2, D3
crates/sesh-gateway/src/core/effects.rs              # D1 (notices)
crates/sesh-gateway/src/core/cx.rs, core/runs/mod.rs # D3
crates/sesh-gateway/src/core/takes.rs                # D4
crates/sesh-gateway/src/features/job/{proof,source}.rs  # D4
crates/sesh-gateway/src/features/{google_mail,google_calendar,google_contacts,google_docs,docs}/  # D3
.specify/memory/constitution.md                      # D5
docs/decisions/0101-*.md                             # the ADR
```

**Structure Decision**: one new core module for the record; the rest sits where the behaviour it changes lives.

## Complexity Tracking

None: no principle is bent.
