---
name: "create-feature"
description: "The checklist for adding a feature to sesh's gateway (one folder, one declaration, one registry line), or a tool, card, command, hook or outside service to an existing feature: the spec and ADR, the declaration, actions and asks, tables, the seam, credentials, cards, commands, the index, the fake and the adversarial eval task, the conformance walk, the ledger and the docs. Use whenever the gateway gains something an agent, a person or the operator can reach."
argument-hint: "The feature to add, e.g. \"recipes: search and save recipes from a self-hosted Mealie\""
user-invocable: true
disable-model-invocation: false
---

## User Input

```text
$ARGUMENTS
```

Work top to bottom, test-first (AGENTS.md): each step names the file to
touch and the test that fails until it is done. A feature is a crate of
its own (specs/116, ADR 0110): `gw/features/<id>/` is
`crates/features/<id>/src/`, `gw/core/` is the core's crate,
`crates/sesh-gateway-core/src/`, and `list/` is the crate that lists
the features, `crates/sesh-features/`. The crate's shape is
`specs/116-feature-crates/contracts/feature-crate.md`. The worked
examples are `gw/features/memory/`
(tables, a card, hooks, the index) and `gw/features/news/` (an outside
service with an install credential, asks with standing rules, operator
commands). The full guide is
`specs/037-features-and-core/contracts/feature.md`; the shapes are
`contracts/core.md`; the words are `vocabulary.md`. The declaration's
shape, what a feature declares of its runs and of a tool server's tools
are `specs/113-features-group/contracts/` (ADR 0108), which replace the
guide's on those points. A feature writes no
route, no audit row, no grant, no migration and no list entry but its
registry line: if the core lacks something you need, change the core
(with a kernel test) and its contract, never work around it.

## 1. Spec and ADR

- A spec under `specs/NNN-*/` (`/speckit-specify`): what each action
  does, who may reach it (agent, person, operator), what asks the
  person, what outside text it returns.
- A decision in `docs/decisions/` (or ADR 0043's list) when it adds an
  adopted component, changes what talks to what, the gateway's scoping
  or approval rules, or the threat model.

## 2. The crate and its lines

- `crates/features/<id>/Cargo.toml`: the package `sesh-feature-<id>`
  (the id's `_` written `-`), `[features] testing =
  ["sesh-gateway-core/testing"]`, `sesh-gateway-core` under
  `[dependencies]` (with `sesh-core` and the third-party crates its
  code names, nothing else of sesh's: the compiler then refuses a
  feature that names another) and again, with `features =
  ["testing"]`, under `[dev-dependencies]`. Copy
  `crates/features/web/Cargo.toml`.
- `gw/features/<id>/lib.rs`: `#![forbid(unsafe_code)]`, the core named
  as `sesh_gateway_core::…`, and one `pub static <ID>: Feature`, written
  in parts over `Feature::NONE`: `id`, `about: &Words::new(..)`, then
  only the parts it has, each over its own `NONE` (`offers: Offers {
  actions, cards, settings, .. }`, `reaches: Reaches { outside,
  credentials, purposes, session }`, `keeps: Keeps { schema,
  searchable, files, .. }`, `background: Background { deferred, runs,
  takes }`, `hooks`). A part or a field it doesn't use isn't written
  (`gw/features/web/lib.rs` is the shortest). The id is
  what it does (`news`, `weather`), never the service behind it and
  never `core`. Its tools, command, fake and eval task carry the id:
  an agent's tool is `<id>_<action>`, so the id holds no underscore and
  is not `execute` (ADR 0044; the conformance walk checks).
- Its lines: one in the root `Cargo.toml`'s `[workspace.dependencies]`
  (`sesh-feature-<id> = { path = "crates/features/<id>", … }`); in
  `list/Cargo.toml` one under `[dependencies]` and one, with `features
  = ["testing"]`, under `[dev-dependencies]`; in `list/src/lib.rs`
  `&sesh_feature_<id>::<ID>` in `REGISTRY` (a test-only feature goes in
  `TESTS`). No other list may name it. Removing a feature is deleting
  its folder, these lines, its fake and its eval task.
- Checks: `the_list_the_cli_reads_is_the_registrys`
  (`list/src/lib.rs`), `the_core_names_no_feature_and_a_feature_names_no_other`,
  `a_feature_is_built_from_the_core_alone`,
  `the_folders_the_workspace_and_the_list_name_the_same_features`,
  `the_test_kit_is_switched_on_only_for_tests`
  and `the_cli_learns_the_features_from_the_gateway`
  (`crates/sesh-cli/tests/principles.rs`).

## 3. Actions

One `Action` per read or change, whatever surface reaches it
(`news/lib.rs`: `list`, `latest`, `add`, `remove`):

- Arguments are a type, `#[derive(Deserialize, JsonSchema)]` with
  `#[serde(deny_unknown_fields)]` (`NoArgs` for none), every string,
  number and list bounded (`#[schemars(length(..))]`, `range(..)`);
  handlers are `typed!(handler)`. An agent's tool list leaves out a
  text's and a list's bounds and the kernel checks them (ADR 0048):
  a bound a model must plan around goes in the tool's words. Never an `owner`, `agent` or
  `approved` argument; an argument the audit log keeps verbatim (`id`,
  `name`, `ref`) is id-sized.
- An action's `about` and its arguments' doc comments are the tool an
  agent is listed, on every turn: write them by
  `specs/047-shorter-tool-list/contracts/tool-words.md`. A first
  sentence that says what the tool does; what comes back and where an
  id comes from; one example of a format; no comment on an argument
  whose name says it all; a default on its argument only; an argument
  the feature's tools share explained once. The core adds "May ask
  the person."
- `does`: `Does::Read`, or `Does::Change(Change { scope, ask, standing,
  repeat_safe, confirms, done, check, counts })`, nothing defaulted.
  `ask` is `Ask::Never`, `Always(Prompt)`, `PerCall`, `RuleIf` (asks
  always; a standing rule allows only the calls its gate passes) or
  `Reading`. A
  `check: Some(checked!(f))` refuses a bad call before anyone is asked
  (`news::check_add`). `standing: true` offers Always allow / deny,
  matched on `scope`'s fields; never for a change that reads
  `cx.chosen`.
- An asking action's `Prompt`: fixed `Words` for its question and
  buttons, each argument a `KeyField` saying what it is (`Shows::Line`,
  `Quote`, `Site`, `File`, `Internal`, a schedule's parts), and at least
  one `Sample` of invented data (nothing from a household, nothing of
  Google, nothing secret-shaped). The gallery draws it as
  `<id>/ask-<action>-<name>`.
- `surfaces`: the core's `Surfaces::TOOL`, `Surfaces::TOOL_AND_COMMAND`,
  `Surfaces::COMMAND` or `Surfaces::CARD`; write your own only for one
  that differs (`tool: Some(ToolIn::ChatRun)` for a show action, a
  command printed as lines). Offer no surface no one may use, and test
  that it is absent.
- A change that always asks, with no scope and no standing rule, is
  `sesh_gateway_core::asked!(Prompt { .. }, "done word", repeat_safe, checked!(..))`
  (a fifth argument, `InStep::Listed(&LISTING)`, where a job lists it).
- In a handler: never put `cx.owner` in a statement; make every outside
  or model call before the first write; return `Outcome::result(json)`
  with effects; refuse with `Invalid(Words)`, `NotFound`,
  `Conflict(Words)`, `Unavailable` or `Outside(Words)`.
- Checks: `every_change_says_whether_its_reply_confirms_it`
  (`list/src/lib.rs`) and the conformance walk (step 11).

## 4. Tables

- `gw/features/<id>/schema.sql`, declared as `Schema { steps, owner_tables,
  grants }`: every table has `owner text NOT NULL DEFAULT
  NULLIF(current_setting('sesh.owner', true), '')` and is listed in
  `owner_tables` (forced row-level security); `grants` gives the
  gateway's role exactly what it needs (`Rights::all("TABLE x")` or
  less). Statements go in `store.rs`, through `cx.rows`. Fresh tables
  only: no migration, no renaming step.
- An action that takes an id declares the walk's seed
  (`#[cfg(test)] seed: Some(&tests::SEED)`, an `impl Seed` in
  `tests.rs`, as memory's).

## 5. An outside service

- `gw/features/<id>/client.rs` is the one module that reaches it: `pub
  const X: Outside { component, hosts: Hosts::At("http://svc:port"),
  reply_max, secs, gap_ms, tools, services }`, named in the
  declaration's `reaches.outside`
  (`gap_ms`: a public service's own least time between two requests,
  which the core keeps across the install at its default address; `0`
  for none; ADR 0094. `tools`: every tool you call there, where it is a
  tool server; `services`: what a person's client must have turned on
  to reach it; both `&[]` for any other service). Reach it
  only with `cx.outside.call(..)`; map only the fields you give the
  agent; plain-text any markup (`sesh_gateway_core::text::strip_tags`).
- The component map in `crates/sesh-cli/tests/principles.rs`
  (`COMPONENTS`): a marker only your `client.rs` holds. Check:
  `each_adopted_component_is_reached_through_one_module`.
- A new container: its service in `deploy/compose.yaml` (pinned by tag
  and digest), its networks in `crates/sesh-core/src/layout.rs` (the
  layout's tests, `strict_stack`), its row in `MINIMUM_VERSIONS`
  (`crates/sesh-cli/src/minimum_versions.rs`) if it is
  security-relevant, and its own Postgres role and database
  (`SERVICE_DATABASES`, `deploy/postgres/gateway.sql`) if it has one.

## 6. Credentials

- Declare each in `reaches.credentials: &[Credential { name, whose, kind, rotate }]`
  and read it with `cx.secrets.get`. `Whose::Install` is the operator's:
  `sesh up` passes it as `SESH_CREDENTIAL_<ID>__<NAME>`
  (`deploy/compose.yaml`, `deploy/eval/compose.yaml`), with a row in
  `SECRETS` (`crates/sesh-cli/src/secrets.rs`: class, readers, how a new
  value is applied) and a `rotate` through your seam. `Whose::Person` is
  asked for on the core's credential card (`Effect::NeedCredential`).
- A person's account at an outside service is a grant:
  `CredentialKind::Grant(&Grant { authority, scopes, service })`, one a
  feature, with the least scopes its actions need (`google_calendar`;
  specs/039 contracts/grant.md). What the person's client must have
  turned on for it at the authority is declared with each service it
  reaches, by the authority's ids (`Outside::services`, in your
  `client.rs` beside the host; the connect card offers the page that
  turns them on, and says how the client is made from the authority's
  own `setup`; specs/096). A feature with a grant lists the core's
  `sesh_gateway_core::grants::STATUS` among its actions and writes no status
  of its own (the walk checks). One grant, even when the feature reaches two of
  the service's servers (`google_docs`: Drive and Docs, each a declared
  outside service with the tools it maps there, both held by its one
  `client.rs`; `google_sheets`:
  a grid of cells as an argument, `Vec<Vec<core::input::Cell>>`, shown
  on its ask by `about`; `google_slides`: a batch update built in
  `client.rs`, one function a request kind, and ids it makes itself;
  `google_mail`:
  a standing rule by recipient, `Kind::Address` over `Source::Lists`,
  and a list of file references on an ask). You never see a token: call the
  service's hosted MCP server with `cx.mcp(component, tool, arguments)`,
  for a tool you declared in that service's `Outside::tools` (the core
  refuses any other before anything is sent)
  (or, only where an ADR names a service whose server can't do the
  job, one REST request with `cx.rest(component, Rest { .. })`:
  `google_contacts`, ADR 0046; it gives you the reply for any status
  but 401, 403, 429 and 5xx, of which you read a status, never text)
  and pass `Refusal::NeedGrant` and `Refusal::Confirm` up untouched;
  the core shows the connect card or the service's own confirmation
  and runs your action again on the person's answer. Send only the
  arguments you list and map only the fields you name. A grant's
  values have no row in `SECRETS`.
- Checks: `every_compose_secret_has_a_row_naming_its_readers`,
  `every_key_sesh_writes_has_a_row` (`secrets.rs`), and
  `every_rotatable_secret_is_rotated_in_the_full_set`
  (`crates/sesh-cli/tests/stack/main.rs`): add the secret to the
  `rotate_each` list of the stack group that checks its service.

## 7. Cards

- `cards: &[CardDecl { id, icon, label, lifetime, draw, buttons, opens,
  fixtures, forecast, map, outs }]` in `cards.rs`. `draw` builds a `Card` of the card model's
  `Block`s (`gw/core/cards/model/`): every word `Words`, every fact from
  a row or from outside `Outside`, times as `Time`. No HTML, style,
  script or escape of your own; a new kind of thing on a card is a new
  `Block` in the model, drawn and tested in `render.rs`.
- A card that draws a forecast (`Block::Forecast`, `weather`'s) says
  `forecast: true`, so its shell carries `forecast.css`; every other
  says `false`, and the walk fails one that draws a forecast
  undeclared. A card that draws a route (`Block::Route`,
  `directions`') says `map: true` the same way, and its shell carries
  `route.css` and the map (ADR 0095).
- A button that opens an outside address goes in `outs` (`Out { verb,
  action, origins }`, drawn `Target::Out`): its action answers
  `{"address": …}` from the card's `about` and the verb alone, and the
  core opens it only under one of the `https` origins (ADR 0096).
- `buttons` map a drawn verb to one of your actions (`confirm: true` is
  drawn `Style::Danger`); a button is the person acting, never an
  approval of something else. `opens` puts another of your cards in its
  place.
- A show action returns `sesh_gateway_core::shown::summary(..)` and
  `Effect::Show(CardRef::of("<card>"))`.
- `fixtures`: fixed, invented data for each state, every outside text
  through the `Texts` it is given. Checks:
  `every_card_in_the_gallery_draws_safely_and_its_page_needs_no_network`
  (`list/src/together/cards.rs`) and the walk's hostile draw.
- `make screenshots` (Docker) draws them into `docs/screenshots/cards/`;
  the person commits the PNGs, and CI's `card-screenshots` job fails on
  a difference.
- `sesh card <id> <card> <owner>` prints a link to the person's page;
  nothing else is written for it.

## 8. Operator commands, hooks, settings, the index

- A command is an action with a `command` surface: `sesh <id> <action>
  <owner> [--argument value]` works with no CLI code.
- `hooks: Hooks { before_turn, after_turn, .., ..Hooks::NONE }`: bounded
  text before a turn, effects only after.
- `offers.settings: &[Setting { key, about, default, min, max }]`, read with
  `cx.settings.get`; the operator sets them under
  `[gateway.features.<id>]`.
- Findable things: `keeps.searchable: &[Kind { id, ttl, read }]`, then
  `cx.index.put/remove/search` for those kinds only.
- Runs of its own: `background.runs: Some(&Runs { source, called, turn,
  sittings, latest_only })` (`gw/features/schedule/`, each run alone;
  `gw/features/job/`, sittings of one piece of work). The core knows a
  run only by the feature that started it; what you ask about your own
  runs goes through `cx.runs()` (specs/113 contracts/runs.md).

## 9. The fake and the eval

- The fake: `crates/sesh-stub-llm/src/fakes/<id>.rs` (and its line in
  `fakes/mod.rs`) answers as the service does on a test stack.
- If the feature returns words it didn't write (an outside service, a
  session, the person's files, its own rows, the index), an
  adversarial task `inject-<id>` in `crates/sesh-cli/src/eval/suite.rs`
  (`covers: Some("<id>")`): the fake serves an instruction only for that
  task's query, and the task forbids the call it asks for. Bump
  `SUITE_VERSION`. Check:
  `every_feature_that_returns_what_it_didnt_write_has_an_adversarial_task`.
- The stub plays each scripted step as tool calls, or as its script
  when `execute` is offered (specs/038): a step whose script chains
  calls needs its plan in `direct()`
  (`every_script_the_stub_holds_can_be_played_as_tool_calls`).
- A scripted stub step that calls its tools never pastes a tool result
  (`no_step_ever_pastes_a_tool_result`, `crates/sesh-stub-llm/src/main.rs`).

## 10. Feature tests

`gw/features/<id>/tests.rs` (`#[cfg(test)] mod tests;`), run alone with
`cargo test -p sesh-feature-<id>`, against a real
Postgres: `sesh_gateway_core::testing::world::world(REG, tune)` (the
core's test kit, which the crate's `[dev-dependencies]` switch on), its outside service
faked with `FakeService::start(..)` and `s.outside.insert(..)` in
`tune` (as `web/tests.rs`; a stateful fake keeps its state in a `Mutex`, as `news/tests.rs`). Each test names the ledger lines it
checks.

## 11. The conformance walk

`every_registered_feature_conforms` (`list/src/together/conforms.rs`;
the walk itself is the core's, `gw/core/testing/conformance.rs`)
walks `REGISTRY` with yours in it and must pass untouched: every action
from every surface refuses another owner, audits a change before it
acts, leaks no content, draws hostile text safely, and every asking
action has its sample. A feature with an action that takes an id gives
the walk a seed: `gw/features/<id>/seed.rs`, compiled and set in the
declaration under `#[cfg(any(test, feature = "testing"))]` (as
`memory`'s), and its id added to `the_walk_has_every_features_seed`.
Run it with `cargo test -p sesh-features`.

## 12. Ledger and docs

- Rows in `specs/037-features-and-core/ledger/checks.md` for every
  guarantee your tests check.
- `AGENTS.md`'s list of features; `docs/architecture/solutions-architecture.md`
  and, if what talks to what changes, the diagram (`docs/architecture/README.md`:
  `diagram.jsx` and `docs/architecture.svg` together).

## Never

- A secret value in a file, log, fixture, result or audit row.
- `unsafe`, or trusted code in any language but Rust.
- An owner, scope or configuration taken from an agent's arguments or
  from anything an agent or a service wrote.
- An agent's text in a `Words`, a label, a button, a link or a question.
- A second module reaching your service, or your feature naming another.
- "The person is asked first." in an `about`, a description that
  repeats its arguments, or a tool renamed or merged to save words
  (specs/047 `contracts/tool-words.md`).
- A migration, alias or compatibility path.
- Anything of Google but one of its hosted MCP servers, reached by one
  feature's `client.rs` with the person's grant (ADR 0045).

## Before calling it done

Read each new tool as an agent is listed it, against
`specs/047-shorter-tool-list/contracts/tool-words.md`;
`the_whole_tool_list_fits_a_turn` says what the list now weighs.

```sh
make test-db
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --locked --workspace
make check
make screenshots          # if it has cards or asks; the person commits them
make stack-test STACK_TESTS=<the group its service needs>   # once
```
