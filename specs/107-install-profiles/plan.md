# Implementation Plan: A stack that follows what its agents use

**Branch**: `claude/project-thread-tpa8mp` | **Date**: 2026-12-22 | **Spec**: [spec.md](spec.md) | **ADR**: 0103

**Input**: Feature specification from `specs/107-install-profiles/spec.md`

## Summary

Each feature declares the profile it belongs to. The gateway's feature
list says each feature's profile and the components it reaches; the
CLI reads both. `sesh up` starts SearXNG, Miniflux and the converter
(and their proxies) only when an agent's features need them, and
removes them when none does; the doctor expects the same set.
`sesh agent add --profile` and `sesh setup` grant a profile's
features. Every container's log is capped at three files of 10 MB.
Rotating a secret of a left-out service works when settings apply it.

## Technical Context

**Language/Version**: Rust (stable, `#![forbid(unsafe_code)]`).
**Primary Dependencies**: none new.
**Storage**: none new; Miniflux's database is kept as today.
**Testing**: `cargo test` (sesh-core, sesh-cli unit tests with the fake host, gateway feature-list tests, principles), CI stack groups.
**Target Platform**: the household Mac (Docker Desktop); CI on Linux.
**Project Type**: the operator's CLI and the Compose files; one field on the gateway's feature declaration.
**Constraints**: the CLI names no feature (ADR 0043 d10, `principles.rs`); build as if fresh.
**Scale/Scope**: one household, a few agents.

## Constitution Check

- **I. The control plane is the only trusted zone**: unchanged; which containers run is decided by the CLI from the agents file and the gateway image's own list. PASS.
- **II. One way out**: a left-out service's proxy is left out with it; no new path. The network table is unchanged, so the doctor's `network-layout` and the strict stack still check every path that exists. PASS.
- **VII. Local-first**: fewer containers on the Mac; nothing new reaches out. PASS.
- **VIII. Adopt before build**: no component added; three become optional. The component map in `principles.rs` is unchanged (no new module reaches one). PASS.
- **X. Every guarantee is executable**: each FR has a unit test, and a stack group checks a left-out service doesn't run. PASS.

## Decisions

### D1. A feature's profile (FR-001)

`core/declare.rs` gains `pub enum Profile { Essential, Personal,
Complete }` (ordered) and `Feature.profile: Profile`. Each feature in
`REGISTRY` sets it as the clarification lists. The test-only features
set `Complete`; the list leaves them out of every profile. A test in
`features/mod.rs` checks Essential ⊂ Personal ⊂ Complete = REGISTRY.

### D2. What the CLI reads (FR-002, FR-003)

`list_json` gains two maps over `REGISTRY`:

- `profiles`: `{"essential": [...], "personal": [...], "complete": [...]}`,
  each cumulative, in registry order.
- `reaches`: feature id → the components it reaches at one address
  (its `Outside`s with `Hosts::At`, and `converter` for a `shelf`
  feature), only for features that reach any.

`gateway_image::Served` parses both and checks every named feature is
served. `host/fake.rs`'s `FAKE_FEATURES` gains them.

### D3. Which services follow features (FR-004, FR-011)

`sesh-core/src/layout.rs` gains

```rust
pub const OPTIONAL: &[(&str, &[&str])] = &[
    ("searxng", &["searxng", "searxng-out"]),
    ("miniflux", &["miniflux", "feeds-out"]),
    ("converter", &["converter"]),
];
```

(component → the services that run for it) and
`pub fn optional_services(reached: &[&str]) -> Vec<&'static str>` and
`left_out(...)`. The CLI's `up::needed(agents, served)` takes every
component any agent's features reach, and returns the optional
services to run. `Up::services` names only those in `base`, and calls
a new `Compose::remove(&[svc])` (`rm --stop --force`) for the optional
services left out, before the gateway is started. The network table is
unchanged: an unused internal network is created only when a service
on it starts, and the gateway's own networks stay.

`deploy/compose.yaml` drops the gateway's `depends_on: searxng`
(FR-005). Postgres's `miniflux` role and database, `DB_LOGINS` and
`SERVICE_DATABASES` are unchanged (FR-011).

### D4. The doctor (FR-006)

`services-healthy`'s fixed list loses the five optional services; the
check adds those `up::needed` returns, as it adds each executor today.
`stack_checks` gets the served list from the gateway image, as
`agent add` does. If the image can't be read, the check expects every
optional service (the old behaviour) and says so in its detail.

### D5. Profiles at the command line (FR-007, FR-008)

`sesh agent add` gains `--profile <name>`; `--features` becomes
optional when `--profile` is given. The grant is the profile's
features, then the named ones, de-duplicated in registry order.
`setup.rs` `features()` shows each profile with the features it adds
and accepts a profile's name, `all` or a list; the answer it offers on
Enter is unchanged (every feature that needs no grant, specs/048
FR-008), since Personal holds grant features.

### D6. Log limits (FR-009)

`compose.yaml` gains `x-logging: &logging` (json-file, 10m, 3) and
`logging: *logging` on every service, including the anchors' users.
The stub, relax and inference files and the generated overlay and
ways-out file write the same block. One unit test reads every Compose
file sesh ships and every generated one from a test install, and
checks each service has it.

### D7. Rotating a left-out service's secret (FR-010)

`secret_cmd.rs`: a reader that is an optional service left out of the
install (D3) is not counted as down. If any such reader remains and
the row's `apply` is not `Settings`, the rotation is refused with
"no agent uses <service>, so its own account can't be changed".

### D8. ADR and docs (FR-012)

ADR 0103 "The stack follows what its agents use", amending ADR 0043
d10 and ADR 0049. The architecture document's component table marks
the three services as running only while an agent's features reach
them, and its Docker row says so and names the log limit. AGENTS.md's
stack section says so. The diagram is unchanged: no component is
added, removed or renamed, and what talks to what is the same; only
when three of them run changes.

## Project Structure

### Documentation (this feature)

```text
specs/107-install-profiles/
├── spec.md
├── plan.md
├── tasks.md
└── checklists/
    ├── requirements.md
    └── stack.md
```

### Source Code (repository root)

```text
crates/sesh-gateway/src/core/declare.rs        # Profile, Feature.profile
crates/sesh-gateway/src/features/*/mod.rs      # each feature's profile
crates/sesh-gateway/src/features/mod.rs        # list_json: profiles, reaches
crates/sesh-core/src/layout.rs                 # OPTIONAL, optional_services
crates/sesh-cli/src/gateway_image.rs           # Served.profiles, .reaches
crates/sesh-cli/src/host/{compose,fake}.rs     # Compose::remove; FAKE_FEATURES
crates/sesh-cli/src/up/mod.rs                  # needed(), services(), remove
crates/sesh-cli/src/up/compose.rs              # overlay logging
crates/sesh-cli/src/ways_out.rs                # logging on its services
crates/sesh-cli/src/doctor/mod.rs              # services-healthy set
crates/sesh-cli/src/agent.rs, main.rs, setup.rs  # --profile
crates/sesh-cli/src/secret_cmd.rs              # D7
deploy/compose*.yaml                           # logging; no depends_on searxng
crates/sesh-cli/tests/stack/                   # a group without the three
docs/decisions/0103-*.md, docs/architecture/   # D8
```

## Complexity Tracking

One more field on `Feature` (the review noted 22). It is the only way
the CLI can learn a feature's profile without naming features, and
REGISTRY stays the one list.
