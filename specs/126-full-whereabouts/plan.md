# Implementation Plan: Where the person is, to the postcode, on request

**Branch**: `claude/126-full-whereabouts` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/126-full-whereabouts/spec.md`

## Summary

The one reverse lookup the core already makes asks the map service at a
finer zoom so it names the postcode, and the seam keeps only the town,
county, state, postcode, country and country code, dropping anything
finer before it leaves the seam. The core's `whereabouts` row keeps that
place beside spec 124's exact point (still one fix, no history, still
used only by weather, places and directions) and a mark for a browser
that refused. The agent's `Now:` line names town, state and country. A
new read, `places.current_location`, gives the agent the place to the
postcode and the point rounded to two decimals, in any run, with its age
and a stale mark past a day. Places takes over the remembered places
section, `memory/places/`, inside memory's folder place: a path belongs
to the feature whose place is its longest prefix, now enforced. Places
saves and changes a place's page with `places.remember`, on the person's
yes to the lines that differ, and keeps `INDEX.md`. No altitude,
heading, speed or street is kept, and no guard on outgoing sends is
added; ADR 0119 amends ADR 0118 decision 6 and records the risk.

## Technical Context

**Language/Version**: Rust (workspace edition and toolchain as on main),
`#![forbid(unsafe_code)]`; the chat app's page in plain ES modules (no
build step, spec 123).

**Primary Dependencies**: as on main (jiff, tokio-postgres, gix,
serde_json, schemars); no new crate.

**Storage**: Postgres: the core's `whereabouts` table gains `place jsonb`
and `location_refused` in place of `town` (data-model.md); the person's
folder (git, gix): places' section `memory/places/`.

**Testing**: `cargo test` (core unit and kernel tests,
`sesh-feature-places`, `sesh-feature-memory`, the conformance walk and
registry tests in `sesh-features`, principles and specs tests in
`sesh-cli`), `node --test app/test/*.test.js`, the stub stack group
`household_stack`, the eval.

**Target Platform**: the home server's Compose stack; the chat app in a
phone's or computer's browser.

**Project Type**: web service with a web page (the gateway and the chat
app).

**Performance Goals**: no turn slower than today; the same number of
reverse lookups as spec 124 (one per kilometre moved), under the map
service's one request a second (ADR 0094).

**Constraints**: built as if fresh (ADR 0043 d30): `whereabouts`' first
step and memory's and places' declarations change with no migration;
one fix, no history; nothing finer than the postcode kept or given to
the agent, and no exact point given to it (spec FR-001, FR-002, FR-005);
nothing of the location in the folder, the audit log or the gateway's
log (FR-003).

**Scale/Scope**: one core table and module, one seam function, the
`Now:` line, the folder's path owner rule, two features (places gains
two actions, a card, a search kind, a hook and a folder place; memory
loses places), the chat app's refusal report and Account, one eval task
added and one changed.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Complies? | How |
| --- | --- | --- |
| I. The control plane is the only trusted zone | Yes | The fix comes only from the owner's signed-in page, as spec 124; the gateway alone keeps it, decides who reads it, and rounds what the agent sees. |
| II. One way out | Yes | No new route. The reverse lookup is the same `geocode` seam, component and path, at a finer zoom (R1). |
| III. Agents never see secrets | Yes | Nothing here is a secret. |
| IV. Per-user isolation | Yes | `whereabouts` stays an owner's row under forced row-level security; `cx.whereabouts_state()` returns only the owner's, only to a feature declaring `location`; negative tests for another owner and an undeclared feature (FR-007). A folder path has one owner feature (R6). |
| V. Side effects need approval | Yes | `places.remember` is asked every time with the lines that differ; `current_location` changes nothing. No send rule changes. |
| VI. Agent-authored content never becomes trusted implicitly | Yes | The map service's words reach the agent and the `Now:` line as outside text through the one escape (FR-008); a place page is data; an agent can't set a fix (spec 124 FR-034). |
| VII. Local-first | Yes | The location stays on the home server and leaves only to the map and weather services the constitution names, as in spec 124. |
| VIII. Adopt before build | Yes | No new component; `geocode` stays the one module reaching Nominatim. |
| IX. Swappable inference | Yes | Unchanged. |
| X. Every guarantee is executable | Yes | Tests that finer levels are never kept, the point is rounded, refused and clear empty the row; `a_folder_path_has_one_owner`; the location writers check in principles.rs; the conformance walk over places' new actions; a stack check for the log and folder (SC-005). |
| XI. sesh knows what it did | Yes | `places.remember` writes through the folder's change record (`folder_changes`) as every folder change does. |
| Threat model | Amended | The agent may now read the person's location to the postcode and a point to about a kilometre, in any run. ADR 0119 amends ADR 0118 decision 6, records the risk of a steered agent sending it and what still holds (R10). |

Post-design re-check (after Phase 1): unchanged.
`contracts/app-api.md` takes no owner from a body and sends no new
field; `data-model.md` keeps one fix and nothing finer than the
postcode; `contracts/places-tools.md` rounds the point;
`contracts/now-line.md` names no postcode or point;
`contracts/folder-places.md` gives each path one owner.

## Project Structure

### Documentation (this feature)

```text
specs/126-full-whereabouts/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── app-api.md          # POST /api/whereabouts/refused, Account
│   ├── now-line.md         # town, state and country
│   ├── places-tools.md     # places.current_location, places.remember
│   └── folder-places.md    # a path's one owner; places' section and index
├── checklists/
└── tasks.md
```

ADR: `docs/decisions/0119-the-agent-may-read-where-the-person-is-to-the-postcode.md`,
written in its task (it names this spec; this plan and the tasks name
it). It amends ADR 0118 decision 6 and records the folder's
longest-prefix owner rule (a change to which module reaches a part of
the person's folder, ADR 0113).

### Source Code (repository root)

```text
crates/sesh-core/src/
└── identity.rs                # Here { town, state, country, age }; the Now: line (contracts/now-line.md)
crates/sesh-gateway-core/src/
├── tables.rs                  # whereabouts: place jsonb, place_lat/lon, location_refused (R3)
├── whereabouts.rs             # Place, Where; set_place; refused; PLACE_KM (R1, R3, R5)
├── seams/geocode.rs           # reverse at zoom 18; place_of reads town to country only (R1)
├── cx.rs                      # cx.whereabouts_state() for features that declare location (R9)
├── relay/whereabouts.rs       # POST /refused; GET adds place and refused (contracts/app-api.md)
├── relay/mod.rs               # the /refused route
├── runs/turn/mod.rs           # Now: from Here
└── folders/mod.rs             # a path's owner is the longest place (R6)
crates/features/places/src/
├── lib.rs                     # current_location, remember; folder Place; search kind place; before_turn; card
├── here.rs                    # new: the current location's result (contracts/places-tools.md)
├── pages.rs                   # new: place pages and INDEX.md (contracts/folder-places.md)
└── tests.rs
crates/features/memory/src/    # places removed: FileKind::Place, PLACES, remember's place fields, its list (R8)
crates/sesh-features/src/together/  # one owner a folder path, over the registry
crates/sesh-cli/src/eval/      # current-location added; place-remembered uses places.remember
crates/sesh-cli/tests/principles.rs  # a_folder_path_has_one_owner; .location_refused( in the writers list
crates/sesh-cli/tests/stack/household.rs  # no point or postcode in the log or folder (SC-005)
crates/sesh-stub-llm/src/      # fakes/places.rs answers /reverse at zoom 18; main.rs scripts use the new tools
app/js/whereabouts.js          # reports a refusal
app/js/account.js              # shows the place and the refused state
app/test/whereabouts.test.js
docs/decisions/0119-…md        # the ADR
```

**Structure Decision**: no new crate. Places stays one crate, built
from the core alone; it reaches the location only through
`cx.whereabouts_state()` and its section only through `cx.folder()`.
The core's one change of rule is in `folders/mod.rs`.

## Complexity Tracking

No violations.
