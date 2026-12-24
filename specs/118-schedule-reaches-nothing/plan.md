# Implementation Plan: A schedule starts on a time, and the gateway reads no page for it

**Branch**: `claude/project-thread-74ow1u` | **Date**: 2026-12-24 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/118-schedule-reaches-nothing/spec.md`

## Summary

On main a schedule can watch a page: `schedule` declares an outside
service that is "any host on the public internet" (`Hosts::Public`),
and at each check the gateway fetches the page an agent named, strips
its tags and keeps a digest (`features/schedule/watch.rs`). It is the
only feature that declares a public host, and the only caller of the
core's request to a whole address (`cx.outside.get`). So the trusted
plane fetches and parses whatever page an agent proposes, by a way out
that is not the egress port.

This plan only removes:

- from `schedule`: the page trigger (`Trigger::Watch`), the `watch`
  argument, `watch.rs`, the pre-read and the comparison in its source,
  the two digest columns, the card's line and sample, and its one
  outside service, so it declares none;
- from the core: the `Hosts` enum and with it "any public host". An
  outside service is declared at one address (`Outside::at`), and the
  handle keeps one way to ask, `cx.outside.call` by component and
  path; `get`, `send` and the look-up of a service by a whole address
  go, with the branch that pinned a public name's addresses;
- what the watcher left elsewhere: the stub's scripted conversation and
  its fake page, the eval's label, the doctor's list of features that
  reach public addresses, the pictures of the ask and the list with a page, and
  the lines in the README, the architecture document and AGENTS.md;
- and records the decision as ADR 0112, which replaces ADR 0029's
  decision 6.

The rule for what is a public address (`outside::public`, `pinned`,
`addresses`) stays where it is, for the egress port, the browser's
site rules and `news`. Tests come first: the declaration test, the
registry test and the structure check are written and seen to fail
before anything is removed.

## Technical Context

**Language/Version**: Rust (stable, pinned), in the gateway's core, the `schedule` feature's crate, the list of features, the CLI and the stub; `#![forbid(unsafe_code)]` as everywhere in the trusted plane.

**Primary Dependencies**: none new and none removed: no crate is in a manifest for the watcher alone (research R5). No change to an image, a Compose file or a network.

**Storage**: the `schedules` table loses two columns, `page_digest` and `seen_digest`, in `features/schedule/schema.sql` and in the rights the feature's role holds. No migration: sesh is built as if fresh (ADR 0043 d30).

**Testing**: `cargo test -p sesh-feature-schedule` for the feature; `cargo test -p sesh-gateway-core` for the handle and the test kit; `cargo test -p sesh-features` for the conformance walk and the registry test; `cargo test -p sesh-cli --test principles` and `--test specs` for the structure checks; `cargo test -p sesh-stub-llm` for the stub; `make check` for everything; `make screenshots` for the gallery. The stack groups run in CI.

**Target Platform**: the gateway in its container.

**Project Type**: a removal inside one service: one feature's trigger and one kind of reach in the core.

**Performance Goals**: none. The scheduler's pass makes no request out before it starts a run, where it read each watched page first.

**Constraints**: nothing is added but tests, the check and the ADR (SC-005). Everything else about schedules is unchanged (FR-009). The public-address rule and its three users are untouched (FR-006).

**Scale/Scope**: `crates/features/schedule/src/` (`watch.rs` deleted; `lib.rs`, `actions.rs`, `trigger.rs`, `source.rs`, `store.rs`, `cards.rs`, `schema.sql`, `tests.rs`); `crates/sesh-gateway-core/src/` (`declare.rs`, `outside.rs`, `seams/mod.rs`, `seams/geocode.rs`, `seams/google_drive.rs`, `kernel/mod.rs` (a comment), `testing/handles.rs`, `testing/probe.rs`, `testing/linked.rs`, `testing/world.rs`, `testing/conformance.rs`); every feature's declaration of an outside service (one field's name); `crates/sesh-features/src/lib.rs` and `src/together/`; `crates/sesh-stub-llm/src/main.rs` and `src/fakes/browser.rs`; `crates/sesh-cli/src/doctor/own_addresses.rs`, `src/eval/mod.rs`, `tests/principles.rs`; `docs/screenshots/cards/schedule/` (the ask's and the list's pictures redrawn); `README.md`, `AGENTS.md`, `docs/architecture/solutions-architecture.md`, `.claude/skills/create-feature/SKILL.md`; ADR 0112, ADR 0029 and the decisions' index.

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1 (unchanged).*

- **I. The control plane is the only trusted zone**: strengthened. The gateway stops fetching and parsing a page an agent named; what is left of a feature's reach is services the operator's install names. PASS.
- **II. One way out**: strengthened. A second way from sesh to an arbitrary web page goes; the agent's browser through the egress port is the only one. No tool, route or listener is added. PASS.
- **III. Agents never see secrets**: untouched. PASS.
- **IV. Per-user isolation**: untouched: a schedule's rows stay under its owner; two columns go. The negative isolation tests stay. PASS.
- **V. Side effects need approval**: untouched: a schedule still starts on the person's yes or their standing rule. PASS.
- **VI. Agent-authored content never becomes trusted implicitly**: strengthened: an address an agent wrote no longer makes the gateway ask anything of anyone. PASS.
- **VII. Local-first**: untouched. PASS.
- **VIII. Adopt before build**: nothing adopted, nothing newly reached. The component map in `principles.rs` loses nothing, since a public host was never a component. PASS.
- **IX. Swappable inference**: untouched. PASS.
- **X. Every guarantee is executable**: strengthened. A structure check fails if the core can name a public host again, if the handle takes a whole address again, or if `schedule` declares any reach; a registry test names the four features that reach nothing. The tests that go are the watcher's own; no other check is weakened, and the two refusals a bad page address had are still refused, as an unknown argument. PASS.
- **XI. sesh knows what it did**: untouched: reading a page was never a recorded outside change. PASS.
- **Development Workflow**: specify, clarify, plan, tasks, analyze, checklist, then implement, test first.

**An ADR is needed** (AGENTS.md step 3): a component boundary changes
(what the gateway talks to: no longer any public host) and so does the
threat model's picture of the gateway's ways out. **ADR 0112, "The
gateway reads no page for a schedule, and a feature reaches only
services at one address"**, in `docs/decisions/`, replaces ADR 0029's
decision 6 and amends ADR 0043 (decision 8: a feature's way out has no
"public internet" kind); it is written in its task (tasks.md), not
here. No amendment to the constitution: no principle changes and no
check is weakened.

## Decisions

- **D1. The trigger is a time, in two shapes.** `Trigger` keeps
  `Every { minutes }` and `Daily { at, days }`; `Watch` goes with
  `Asked.watch`, `watched()` and its arms. `Propose` is
  `deny_unknown_fields`, so a call that names `watch` is refused as any
  unknown argument is, before anyone is asked (FR-003); no word of the
  refusal is written for it.
- **D2. The source loses its pre-read.** `source.rs` no longer reads
  pages before the pass's transaction, compares nothing and writes no
  digest; `Ran` and the `UPDATE` in `store.rs` lose the two fields.
  A run's quiet end (`schedule.nothing`) and everything in FR-009 are
  not touched.
- **D3. `schedule` declares no reach.** `reaches` is `Reaches::NONE`
  (the field is left out of the declaration); `watch.rs` is deleted
  with its `PAGES`, `digest`, `address_ok`, `compare` and `read`.
- **D4. An outside service is at one address, and that is its only
  kind.** `Outside { hosts: Hosts }` becomes `Outside { at: &'static
  str }`; the `Hosts` enum is deleted, not left with one case (ADR 0043
  d30: no leftover of an older shape). Every declaration changes one
  field's name; nothing else about a declaration changes. (research R1)
- **D5. The handle asks by component and path only.** `Http::get`,
  `Http::send`, `service()` and the public branch of `request()` go;
  `call` stays as it is. `NOT_PUBLIC`'s words go from `outside.rs` if
  nothing else there says them. `public`, `addresses`, `pinned` and
  `Unpinned` stay, for the egress port, `browser`'s `sites.rs` and
  `news`' `client.rs` (FR-006). (research R2)
- **D6. The test kit follows.** The kit's `get` action (a whole
  address) and the probe's `fetch` with `public` go, with the half of
  `only_declared_hosts_and_never_the_home_network_for_the_public_internet`
  that drove them; what stays proves that a component not declared and
  a path that leaves its address are refused unsent. `probe-web` goes.
- **D7. The checks.** (a) `features/schedule/tests.rs`: the
  declaration reaches nothing and `propose` has no `watch` key; a call
  that names a page is refused and nobody is asked. (b)
  `sesh-features/src/together/`: `job`, `library`, `memory` and
  `schedule`, and only those, declare no outside service, credential,
  grant or session (SC-002). (c) `principles.rs`,
  `a_feature_reaches_only_services_at_one_address`: the core's sources
  name no `Hosts`, the handle has no `get` or `send`, and `schedule`'s
  sources hold no `Outside`, `cx.outside`, `cx.mcp`, `cx.rest` or
  `cx.session` (FR-013), with a planted case that fails each.
- **D8. The stub, the fakes and the eval.** The stub loses
  `SCHEDULE_WATCH`, its `schedule-watch` name, the stored request
  "Tell me what changed at the pier." and its test lines; the browser
  fake loses `/pier`. The eval's list of labels loses "Runs when this
  page changes". No stack group or eval task drove the watch
  (research R4), so none changes.
- **D9. The doctor.** `own-addresses` names `browser` and `news` as
  the features that reach public addresses an agent gives; `schedule`
  leaves the list and the comment.
- **D10. The pictures.** `propose`'s sample `watch` becomes `every`
  (the ask made outside a stored chat, on an interval), so the
  gallery's four `ask-propose-watch-*` pictures give way to four
  `ask-propose-every-*`; the list card's paused schedule runs on an
  interval, so that card's pictures are redrawn. No picture outside
  `schedule`'s changes (`make screenshots`, and CI's
  `card-screenshots`, say so). (research R6)
- **D11. The documents.** README's `schedule` row, the architecture
  document's bullet and acceptance line, AGENTS.md (a new hard rule:
  a feature reaches only services at one address, and `schedule`
  reaches nothing), the `create-feature` skill's example, ADR 0029
  (decision 6 marked replaced by ADR 0112) and the decisions' index.
  The diagram names no watch and does not change. README's open item
  on schedules that start on an event stays open (FR-011).

## Project Structure

### Documentation (this feature)

```text
specs/118-schedule-reaches-nothing/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   └── outside.md       # what a feature declares and may ask, after
├── checklists/
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/features/schedule/src/
├── watch.rs             # deleted
├── lib.rs               # no `mod watch`, no outside service, no `watch` key; the sample is `every`
├── actions.rs           # `Propose` without `watch`
├── trigger.rs           # two triggers
├── source.rs            # no pre-read, no digest
├── store.rs             # no digest fields
├── cards.rs             # no "Watches" line; the fixture's paused schedule is on an interval
├── schema.sql           # two columns out
└── tests.rs             # the watcher's test out; the declaration test

crates/sesh-gateway-core/src/
├── declare.rs           # `Outside::at`; no `Hosts`
├── outside.rs           # `call` only; the public branch out
├── seams/               # mod.rs, geocode.rs, google_drive.rs: the field's name
└── testing/             # handles.rs, probe.rs, linked.rs, world.rs, conformance.rs

crates/features/*/src/   # each declared service: `at: "…"`
crates/sesh-features/src/
├── lib.rs               # `list_json` lists every declared service
└── together/            # the registry test (D7 b)

crates/sesh-stub-llm/src/
├── main.rs              # the scripted watch out
└── fakes/browser.rs     # `/pier` out

crates/sesh-cli/
├── src/doctor/own_addresses.rs
├── src/eval/mod.rs
└── tests/principles.rs  # the structure check (D7 c)

docs/decisions/0112-*.md, 0029-schedules.md, README.md
docs/architecture/solutions-architecture.md
docs/screenshots/cards/schedule/   # ask-propose-watch-* out, ask-propose-every-* in, list redrawn
README.md, AGENTS.md, .claude/skills/create-feature/SKILL.md
```

**Structure Decision**: no new module, crate or file but the spec's
own, the ADR and one contract; the change is inside the crates above.

## Complexity Tracking

No violation to justify.
