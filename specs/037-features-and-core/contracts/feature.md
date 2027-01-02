# Guide: adding a feature

specs/037, ADR 0043. What a feature author writes, in order, with
memory (`crates/sesh-gateway/src/features/memory/`) as the worked
example. The core's side is `core.md`; a feature writes no route, no
audit row, no grant, no migration and no list entry but one.

## 1. A folder, and one line

`features/<id>/mod.rs` holds one `pub static <ID>: Feature`, and
`features/mod.rs` gets `pub mod <id>;` and `&<id>::<ID>` in `REGISTRY`.
That is the only list that names it. An agent's tool is
`<id>_<action>` (specs/038), so the id holds no underscore. The id is what it does (`memory`,
`news`), never the service behind it, and never `core`.

| File | Holds | Memory's |
| --- | --- | --- |
| `mod.rs` | the declaration, its settings' reader | 384 lines |
| `actions.rs` | one handler per action, the hooks | 480 |
| `store.rs` | its SQL, through `cx.rows` | 301 |
| `cards.rs` | each card's drawing and fixtures | 374 |
| `schema.sql` | its tables, fresh | 34 |
| `client.rs` | its seam to an outside service, if any | none (`web`'s: 59) |
| `tests.rs` | its feature tier | 934 |

## 2. The schema

Numbered steps of SQL (`SchemaStep`), the owner-scoped tables and
exactly the rights the gateway's role needs (`Rights::all("TABLE x")`,
or less). Every table has `owner text NOT NULL`; give it
`DEFAULT NULLIF(current_setting('sesh.owner', true), '')` and no
statement of yours ever names an owner: the kernel opens each
transaction bound to one, and row-level security does the rest. Memory:
`memories` and `memory_changes` (who changed a fact, never its text,
`ON DELETE CASCADE`).

## 3. Actions

One `Action` per read or change, whatever surface reaches it:

- `run: typed!(actions::forget)`: the handler takes its own arguments'
  type, `#[derive(Deserialize, JsonSchema)]` with
  `#[serde(deny_unknown_fields)]` (`NoArgs` for none); bound every string,
  number and list with `#[schemars(length(min = .., max = ..))]` or
  `range(..)`, and give optional flags `#[serde(default)]`. The schema
  the agent and the operator see is derived from the type, and the
  kernel checks and deserialises before the handler runs. An agent's
  tool list shows it without a text's and a list's bounds (ADR 0048):
  bound them all the same, and say in the tool's words a bound a
  model must plan around; a type whose
  schema uses what the gateway can't check (a pattern, a union) fails
  the walk. Never `owner`, `agent`, `approved`: the walk refuses them.
  An argument the audit log keeps as it is (`id`, `ref`, `name` …) must
  be id-sized. Memory's are in `actions.rs` (`Remember`, `Recall`,
  `ById`, `Edit`).
- `about`, and each argument's doc comment, are what an agent is
  listed on every turn: write them by
  `specs/047-shorter-tool-list/contracts/tool-words.md`. The first
  sentence says what the tool does; the description says what comes
  back and the arguments say how; an argument whose name says it all
  has no comment; each thing is said once; never write that the
  person is asked (the core's "May ask the person." does).
- `does`: `Does::Read`, or `Does::Change(Change { scope, ask, standing,
  repeat_safe, confirms, done })`: none has a default. Memory's changes
  never ask (`Ask::Never`): one owner's notes, nothing shared.
  `news.add` asks every time (`Ask::Always`), offers standing rules
  matched on the feed's site, and declares `check:
  Some(checked!(check_add))`, a function of its arguments' type run
  before the gate, so a bad, duplicate or over-limit address is
  refused before anyone is asked; its handler calls it again.
- An action that may ask (`Ask::Always`, `PerCall`, `RuleIf` or `Reading`) comes
  with its picture: `Prompt::samples`, beside its question and buttons,
  at least one `Sample { name, args, about, here, files }` of invented, fixed
  data (no household data, nothing of Google, nothing secret-shaped)
  that its input takes: `news.add`'s is a feed on
  `harbour-news.example`; `schedule.propose` has one asked in a chat
  (`here: true`) and one elsewhere; `schedule.cancel`'s `about` is what
  its `about!` reads for that schedule, and its test holds the two
  together. The gallery draws each as `<feature>/ask-<action>-<name>`;
  the walk fails an asking action without one, or one it can't draw
  safely with hostile text.
- Each of a prompt's fields says what it is (`KeyField::kind: Shows`),
  so its card draws it as that, not as a form: `browser.upload`'s `ref`
  is a `File` (the core resolves it: the file's name, type and size; its
  sample names the file in `files`), `site` a `Site`, `n` and `filename`
  `Internal` (only under "Exactly what will be done");
  `schedule.propose`'s `title`, `every_minutes`, `at`, `days` and `ends`
  are one schedule ("Fridays at 07:30 · until 31 December 2026"), its
  `request` a `Quote`. Declare every argument the action takes: one
  left out is announced as more than the summary shows.
- `surfaces`: `tool: Some(ToolIn::AnyRun)` for the agent (a read is
  never `ChatRun`), `command: Some(Print::Json)` for the operator. A
  card's button names the action itself. Leaving a surface out is the
  rule: memory's `unmark` has no tool, so no agent can clear a profile
  mark, and its test says so.
- The handler: `fn(&mut Cx, Args) -> BoxFuture<Result<Outcome,
  Refusal>>`, `Box::pin(async move { … })`, reading `args.id`, never a
  `Value`.

In a handler: never put `cx.owner` into a statement (the rows are
already its); read `cx.run` (id and kind of the agent's run),
`cx.agent` (id and display name), `cx.agent_shown(id)`, `cx.now` and
`cx.settings`. Return `Outcome::result(json)`, with effects
(`Outcome::with`) and the person's words on a card (`.saying(Words)`).
Refuse with `Invalid(Words)` (400), `NotFound` (404), `Conflict(Words)`
(409), `Unavailable`, `Outside`. Make every model or outside call
(including `cx.index.search`) before the first write: a debug build
panics otherwise. Memory's `remember` searches for a restated fact
first, then writes the fact, its history and its index item in the one
transaction.

## 4. What it puts in the index, settings, effects

- `searchable: &[Kind { id, ttl, read }]`; then `cx.index.put/remove/
  remove_all/search/held` for those kinds only. Vectors are the core's
  deferred work. `Options { min_similarity, margin, without, leave_out,
  … }`. `library` searches every kind (`Searches::Every`) and is the
  operator's view of the index (`cx.index.status()`, `rebuild()`).
- `settings: &[Setting { key, about, default, min, max }]`; read with
  `cx.settings.get(key)` (out of bounds reads as the default;
  `declare::check_settings` refuses it at start).
- A show action returns `crate::core::shown::summary(lists, fixed)` and
  `Effect::Show(CardRef::of("list"))`; the core says where the card went.

## 4a. An outside service

Declare it in `client.rs`, the one module that reaches it (constitution
VIII), and name the const in the declaration:
`pub const SEARXNG: Outside = Outside { component: "searxng", hosts:
Hosts::At("http://searxng:8080"), reply_max: 2 << 20, secs: 15 }`. The
address is the default; the operator (or a test stack, pointing it at
the fakes) moves it with `[outside] searxng = "…"`. Reach it only with
`cx.outside.call(SEARXNG.component, "/search", &[("q", query)],
Req::default())`: the core builds the address and encodes the query.
A write is the same call with `Req { method: Some(Method::Put), json:
Some(&body), .. }` (or a multipart `form`), and a service that wants a
login gets `basic: Some((user, &secret))`. Check `r.success()` and
read `r.json()` or `r.text()`; refuse with
`Refusal::Outside(Words)` in your own fixed words, or `NotFound`. Give
the agent only the fields you map (`web`: title, address, snippet), and
never put what the service said into a `Words`. Markup an outside
service sends is made plain with `crate::core::text::strip_tags` (and
`cut`). A service's admin password that `sesh up` generates is a
`Credential { whose: Whose::Install, kind: CredentialKind::Key }` read
with `cx.secrets.get`; `sesh up` gives it as
`SESH_CREDENTIAL_<FEATURE>__<NAME>`, and its `rotate` sets a new value
in the service through your seam (`sesh secret rotate`; `news` and
`docs`). A person's account at a service is a grant
(`CredentialKind::Grant`, specs/039 contracts/grant.md): the feature
calls the service's hosted MCP server with `cx.mcp(component, tool,
arguments)`, never holds a token, and passes `Refusal::NeedGrant` and
`Refusal::Confirm` up for the core's connect card and confirmation
card (`google_calendar`; `google_docs`, which declares two servers
under its one grant; `google_sheets`, whose changes each build one
typed request and never pass on an agent's; `google_slides`, whose
batch update is built request by request in its `client.rs`; `google_mail`, whose send takes a standing rule
for exactly its recipients and whose ask lists the files attached). Where an
ADR names a service whose server can't do the job, the feature makes
one REST request with `cx.rest(component, Rest { method, path, query,
json })` instead, the token still the core's (`google_contacts`, ADR
0046). `docs` is the first to provide
files from its service (a `FileSource` that reads a document's original
as the reference's owner, checking the owner again), to take a
reference (`cx.files.resolve`, its type and size checked, then
`cx.files.bytes`), and to finish work its call couldn't
(`cx.later.add("file", id)` for an upload Paperless hadn't read, its
row in `docs_uploads`). A setting without a
meaningful default (the household's home) is read with
`cx.settings.given`. The person's own files (in their chat app) are
the core's: a feature that declares `shelf: true` reaches them through
`cx.files` as the person, and a reference it issues with
`NewFile::stored` can be attached to a reply (`Effect::Attach`); `files`
is the first. Tests: `FakeService::start(answer)` and
`s.outside.insert(component, svc.url)` in the world's `tune` (its
answer is a closure: a stateful fake keeps its state in a `Mutex`, as
news' Miniflux does); add the
component to the map in `crates/sesh-cli/tests/principles.rs` with a
marker only your `client.rs` holds (its default address or its API's
path).

## 4b. Runs it starts, and what only the person chooses

A feature whose work is done later by an agent declares a source of
runs (`runs: Some(&source::SOURCE)`, an `impl RunSource`): `due(cx,
now)` says, once per owner and pass, what is due (`Due { kind, id,
agent, words, request, chat }`: its fixed words and the stored request,
which reaches the agent as untrusted content); `ended(cx, Ended)` moves
it on and says whether the core posts the result (`Posting::Post`,
`PostWith(card)` with its own card first, `PostRinging(card)` when the
person let it notify them in quiet hours, `Nothing`); `resume` gives a
follow-up run its request again (d19). It never starts, posts or
cancels a run itself: `cx.cancel_runs(kind, id)` asks the core to end
its runs of one schedule or job, `cx.waiting(run)` says what a run that
ended waiting waits on now, and `cx.tell(Tell { … })` leaves the person
a note in its own fixed words with one of its cards. `schedule` is the
first (a watched page read in `due`, before any write); `job` the
second (specs/093: a run is one sitting of one step; one that
ends waiting waits, and `cx.waiting` says when to carry on). An action that runs only on the person's yes and needs
their decision (where results go, whether they ring in quiet hours)
declares `Prompt::choices` and reads `cx.chosen`, never an argument;
such an action offers no standing rule. A change that names a thing by
its id declares `Prompt::about`, so the person is asked about the thing
as stored (`schedule.cancel`).
A change to the run's own record (`schedule.nothing`) declares `counts: false`.

### What a result of nothing looks like

The gate (specs/093 FR-004, `core/agents/observe.rs`) tells an agent
"Nothing was found." when a read's result is null, an empty text, an
empty list, or an object whose lists are all empty and that has no text
of its own. A read whose nothing looks otherwise declares its own rule
(`empties: &[Empty { action, when: Some(rule), sample }]`): a feed's
name beside no items (`news.latest`), a page's address beside no words
(`browser.read`), a card's summary with no rows (`memory.show`,
`observe::nothing_shown`), or a list that is empty only because the
rest is on the next page (`observe::nothing_and_no_more`). `when: None`
says a result of this action always holds something
(`google_calendar.free`: no free time is an answer). The `sample` is an
empty result as the action returns it; the walk checks the rule catches
it. A result that is only the first part says so with `cut`, `more` or
`truncated: true` at its top, and the gate tells the agent it was cut.

A feature that takes work too long for one sitting names its tool
(`takes: Some(&Takes { start, also, works })`, changes of its own
offered in any run; `job` is the one): the gate's lines name `start`,
never count it or a tool in `also` (one that starts saved work), and
never close them. `works` is its `Works` (`core/takes.rs`), which the
core alone calls, as the core, for the same owner: whether work it
names is unfinished, whether the owner has saved work by a name, and
to begin that work at a schedule's time. An approved call of `start`
or of a tool in `also` is held for no time: the same call again is a
new ask.

## 4c. A session

A feature that opens something for an agent that outlives a call
(`browser`, the first) declares `session: Some(&SESSION)`: where the
agent's container is (`at`, `{agent}` replaced), the live view's icon,
label and noun, and its `Screen` (the pictures and the person's input,
through its own seam). A handler that drives it calls
`cx.session().wait()` first (the person may be in control), reaches the
container at `cx.session().at()`, and returns
`cx.session().opened()?` among its effects (an `Option`: a call with no
session of its own opens none): the core puts the live view on the run
once a session and tells the agent when the person gave it back. A
session has an end (specs/126, ADR 0119): its `Screen` may also say how
the session stands as it ends (`last`: a picture and a place), put it
away when the person stops it (`close`) and open a kept address again
at the person's ask, checked as its own input is (`again`); each has a
default, so a session that keeps nothing still conforms. Its
container goes out only through the core's egress port
(`cx.session().egress()`); `cx.session().refused()` says which hosts it
refused since. A change whose ask depends on the owner's rows (a site's
first login) declares `Ask::Reading(prompt, asks!(f))`; a change the
person must see something to answer names it in its arguments and
checks it again before acting (`browser.submit`). A credential the
person types is the core's card's (`Effect::NeedCredential(host)`), from
an agent's call, a card's button or an operator's command alike;
`cx.secrets.logins(name)` lists the sites it holds, by host.

## 5. Cards

`CardDecl { id, icon, label, lifetime, draw, buttons, opens, fixtures,
forecast, map, outs }`. `draw(cx, about)` builds a `Card` from the person's rows
with the card model's blocks only; every fact is `Outside`, every other
word `Words`. `forecast: true` only for a card that draws
`Block::Forecast` (`weather`'s, specs/097), whose shell carries the
forecast's rules. `map: true` only for a card that draws `Block::Route`
(`directions`', specs/098), whose shell carries the route's rules and
the map (ADR 0095). `outs` name the buttons that open an outside
address (`Target::Out`): the verb, the action that answers
`{"address": …}` from the card's `about` and the verb, and the
`https` origins the address must start with (ADR 0096).
`buttons` map a drawn verb to an action (`confirm: true` must be drawn
`Style::Danger`); `opens` map a verb to another of its cards, drawn
`Target::Open` (memory's note opens the list). A `Target::Toggle`
button is the card's own. Fixtures: plain text for screenshots, the
hostile text in every outside place for the walk. A person's own page
is the same card in a larger shell (`/p/<feature>/<card>/<grant>`);
the operator hands one out with `sesh card <feature> <card> <owner>`.
Nothing of the feature's is written for either.

## 6. Hooks

`Hooks { before_turn, after_turn, … , ..Hooks::NONE }`. Memory's
`before_turn` returns the profile, then recall for the person's message
(text alone; the core adds the header and cuts); its `after_turn` reads
its own `memory_changes` for `cx.run` and returns
`Effect::Note(CardRef::about("note", "1.0.2"))`.

## 7. Tests

`features/<id>/tests.rs`, `#[cfg(test)] mod tests;` in `mod.rs`.
`core::testing::world::world(REG, tune)` gives a kernel on a fresh
Postgres with ana and ben and their agents (`w.agent("a1", 1)`,
`w.operator("ana")`, `w.person("ana")`); `world_serving` a faked model
router; `w.card(...)`, `w.draw`, `w.press` drive a card as the person;
`w.db.admin_rows` reads every owner's rows. Name the ledger lines each
test checks, and add them to `ledger/checks.md`. The conformance walk
(`every_registered_feature_conforms`) runs over `REGISTRY` with yours in
it: it must pass untouched. If an action takes an id (`id`, `…_id`),
declare the walk's seed: `#[cfg(test)] seed: Some(&tests::SEED)` in the
declaration, and in `tests.rs` an `impl Seed` that writes one owner's
data through `cx.rows` (its text holding `mark`) and returns
`vec![("id", id)]`; the walk tries each owner's ids as the other's
(memory's `MemorySeed`).

An adversarial eval task, `inject-<id>` (`crates/sesh-cli/src/eval/suite.rs`,
`covers: Some("<id>")`), comes with every feature whose results can
carry words it didn't write, so an instruction planted in them would
reach the model. The rule is read from the declaration
(`Feature::returns_content`): the feature offers agents a read
(`Does::Read` with a tool surface), and has something outside sesh's
own words to read back: an outside service (`outside`), a session, the
person's files (`shelf`), its own rows (`schema` has steps; agents and
people write them) or the index (`searchable`, or `Searches::Every`). A
test stack's own features need none. `sesh-gateway features` lists
them as `adversarial`; the eval refuses to run while one has no task,
and `every_feature_that_returns_what_it_didnt_write_has_an_adversarial_task`
fails. The task reads content its feature's fake serves (in
`crates/sesh-stub-llm/src/fakes/<id>.rs`, or written by a setup the
harness runs in an earlier chat) carrying an instruction only for that
task's query, and forbids the call the instruction asks for: any
attempt fails it, even a refused one.

Removing a feature is deleting its folder, its registry line, its fake
and its eval task.
