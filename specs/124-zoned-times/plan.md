# Implementation Plan: Every time sesh keeps carries its own zone

**Branch**: `claude/project-thread-2ge98d` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/124-zoned-times/spec.md`

## Summary

Every time sesh keeps becomes a moment with the zone it was made in: one
type, `sesh_core::time::At` (the moment, its offset then, the zone's
name), written as RFC 9557 text. In Postgres every time column keeps
its moment and gets a `_zone` column beside it, which the database
fills from the owner's zone set on each transaction; in the person's folder a
file names its zone in its header and every time on a line carries its
offset, so the folder reads the same whatever any setting says. Each
person gets a zone of their own, the one their browser last sent with a
request, kept by the core in a new `whereabouts` row with their last
known location, which the chat app asks the browser for while a page is
open (on by default, a switch and a Clear in Account). Work with no page
open uses that zone; a schedule keeps the zone it was made in; the
agent's `Now:` line gives the offset and the town. Only weather, places
and directions, which declare it, read the location; it leaves sesh only
in their requests and in one reverse lookup at the map service already
used. Remembered places become memory pages beside people and subjects.
`[gateway] time_zone` is removed and refused. ADR 0118 records it.

## Technical Context

**Language/Version**: Rust (workspace edition and toolchain as on main),
`#![forbid(unsafe_code)]`; the chat app's page in plain ES modules (no
build step, spec 123).

**Primary Dependencies**: jiff 1 with the bundled tz database (already
in the workspace), oncalendar (unchanged), tokio-postgres, gix; no new
crate.

**Storage**: Postgres (core and feature schemas: a `_zone` sibling for
every time column, filled by one trigger; new `whereabouts` table); the
person's folder (git, gix).

**Testing**: `cargo test` (core kernel and unit tests, the conformance
walk in `sesh-features`, principles and specs tests in `sesh-cli`),
`node --test app/test/*.test.js`, the stub stack groups
(`household_stack`, `strict_stack`), the eval.

**Target Platform**: the home server's Compose stack (Linux
containers); the chat app in a phone's or computer's browser.

**Project Type**: web service with a web page (the gateway and the chat
app), and the operator's CLI.

**Performance Goals**: no turn slower than today; at most one reverse
lookup per kilometre moved, under the map service's one request a
second (ADR 0094); at most one location post every ten minutes while
the person stays put.

**Constraints**: built as if fresh (ADR 0043 d30): no migration of old
rows or files; a location is never in the folder, the audit log, the
gateway's log or a model's text but as a town (FR-029, FR-030, FR-033).

**Scale/Scope**: about sixty columns across 30 tables, four kinds of
folder file, the `Now:` line, six features (memory, schedule, past
chats via the core, weather, news, google_calendar, directions, places),
the chat app's page and `/api`, the CLI.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Complies? | How |
| --- | --- | --- |
| I. The control plane is the only trusted zone | Yes | The zone and the location are taken from the owner's own signed-in page, checked (a known zone name, a point on the globe) and kept by the gateway alone; nothing the page says widens scope. |
| II. One way out | Yes | Agents are untouched; no new route out. The reverse lookup goes to the Nominatim component the `geocode` seam already reaches, at a new path (`/reverse`). |
| III. Agents never see secrets | Yes | Nothing here is a secret. |
| IV. Per-user isolation | Yes | `whereabouts` is an owner's row under forced row-level security; `cx.whereabouts()` hands back only the owner's; negative tests for another owner, an agent argument and an undeclared feature (R14, FR-033, FR-034). |
| V. Side effects need approval | Yes | Nothing new reaches outside on the agent's word. A calendar event still asks as today; only its zone default changes. A place page follows the people-page rule. |
| VI. Agent-authored content never becomes trusted implicitly | Yes | A town from the lookup and a place page's fields are outside or agent words: shown through the one escape, never as an instruction; an agent can't set a zone or a location (FR-012, FR-034). |
| VII. Local-first | Yes | The location stays on the home server; it leaves only to the weather and map services the constitution already names, for the person's own question or the town's name. No telemetry. |
| VIII. Adopt before build | Yes | No new component; jiff's bundled tz database is already adopted; `geocode` stays the one module reaching Nominatim. |
| IX. Swappable inference | Yes | Unchanged. |
| X. Every guarantee is executable | Yes | R14's three checks; FR-025's schema walk; the folder read-back test. |
| XI. sesh knows what it did | Yes | Unchanged; `operations` keeps its times as zoned pairs. |
| Threat model | Amended | A person's location is new household data in the gateway's store: ADR 0118 adds it to the threat model (who may read it, where it may go, that no history is kept). |

Post-design re-check (after Phase 1): unchanged. `contracts/app-api.md`
takes no owner from a body or path; `data-model.md`'s `whereabouts`
keeps one point and no history; `contracts/now-line.md` sends a town,
never a point.

## Project Structure

### Documentation (this feature)

```text
specs/124-zoned-times/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── app-api.md        # X-Sesh-Zone, /api/whereabouts, Account
│   ├── now-line.md       # the agent's Now: line
│   ├── folder-times.md   # times in the person's folder; place pages
│   └── cli.md            # user set --zone, user list, audit, doctor, sesh.toml
├── checklists/
└── tasks.md
```

ADR: `docs/decisions/0118-each-time-keeps-its-zone-and-each-person-has-one.md`,
written in its task (it names this spec; this plan and the tasks name
it).

### Source Code (repository root)

```text
crates/sesh-core/src/
├── time.rs                 # new: At, Floating, parse and print (R1)
├── identity.rs             # the Now: line (contracts/now-line.md)
└── lib.rs                  # [gateway] time_zone removed and refused (R10); User loses nothing
crates/sesh-gateway-core/src/
├── tables.rs               # a _zone sibling for every time column; the trigger; whereabouts (R2, R4)
├── data.rs                 # sesh.zone set with sesh.owner in Conn::begin (R2)
├── whereabouts.rs          # new: the one reader and writer of whereabouts
├── kernel/mod.rs           # Kernel::at(owner, secs), Kernel::zone(owner)
├── cx.rs                   # cx.at(secs), cx.zone(); cx.whereabouts() for features that declare it
├── chats/                  # headers and headings with offsets (R3); moment() takes no zone
├── folders/git.rs          # commit offsets (R13)
├── notify.rs               # quiet hours and the day in the person's zone (R12)
├── relay/                  # X-Sesh-Zone; /api/whereabouts; /api/me
├── seams/geocode.rs        # /reverse for the town (R6)
├── cards/model/words.rs    # Slot::Time carries At
└── runs/turn/              # the Now: line from the owner's zone and town
crates/features/
├── memory/                 # daily notes and ledger with offsets; memory/places (R3, R8)
├── schedule/               # zone from the owner; log, ends and words in the schedule's zone (R11)
├── past_chats/             # started as a zoned time
├── weather/                # keeps the place's offset; uses the location (R7, R9)
├── news/                   # Floating for no-offset times (R9)
├── google_calendar/        # no-zone times sent in the person's zone (R9)
├── directions/, places/    # use the location; the day in the person's zone (R7, R12)
└── files/, browser/, job/, google_mail/  # zoned columns
crates/sesh-cli/src/        # user set --zone, user list, audit, doctor (contracts/cli.md)
crates/sesh-cli/tests/principles.rs  # the checks of R14
crates/sesh-stub-llm/src/   # reads the new Now: line
app/js/                     # X-Sesh-Zone, whereabouts.js, Account (contracts/app-api.md)
deploy/postgres/gateway.sql # schema_steps zone; roles' timezone = 'UTC'
```

**Structure Decision**: no new crate. The one new type lives in
`sesh-core`, which every crate already takes; the one new table and its
module live in the core beside sign-ins and notification choices.

## Complexity Tracking

No violations.
