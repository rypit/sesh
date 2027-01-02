# Contract: the core and a feature's declaration

specs/037, ADR 0043. This is the shape to build. It is a design, not
code that exists: names may change as they are written, the rules may
not. Where a rule comes from a decision, the decision's number in
ADR 0043 is given as `dN`. `gw/` is `crates/sesh-gateway/src/`.

## 1. Layout

```
gw/
  main.rs            builds the core, registers the features, serves
  core/
    kernel/          the one path an action takes (§4)
    declare.rs       Feature, Action, Card, Hook … (§2, §3)
    cx.rs            Cx, Actor, Outcome, Effect (§4, §7)
    data.rs          the pool, the transaction, the owner-bound handle (§5)
    audit.rs         the only writer of the audit log, and its summaries
    policy.rs        standing rules: matching and their store
    asks.rs          the asks an agent's changes wait on
    input.rs         an action's arguments: its type, the schema derived from it, checked
    directory.rs     who the people and agents are
    tables.rs        the core's own schema
    runs/            runs, their record, the scheduler, posting (§6)
    agents/          the agent's surface: the MCP tools, the executor's /call, capabilities, the token check (§14)
    relay/           the chat listener: starts a chat's run (§14)
    hooks.rs         the hooks' call sites and contracts (§12)
    notify.rs        notifications' words, quiet hours and limits (§7)
    effects.rs       effects and notices (§7)
    cards/           the card model (model/), grants, the card routes, the core's own cards (§8)
    index/           the index and its deferred embedding (§9a)
    refs.rs          file references and the person's stored files (§9)
    credentials.rs   cx.secrets: a feature's declared credentials
    grants.rs        a person's grant at an authority: consent, the refresh token, access tokens (specs/039)
    mcp_out.rs       cx.mcp: one stateless tool call on a declared hosted MCP server, with the person's grant; its headers repeat its method and tool (specs/044)
    rest_out.rs      cx.rest: one HTTPS request to a declared service, with the person's grant (specs/043)
    confirm.rs       an outside service's own confirmation: stored, answered by the person; a change run again, a read's answer kept for the agent's next same call
    outside.rs       cx.outside: declared hosts, replies under a limit, the public-address rule (`pinned`)
    egress.rs        the egress port: the one way out of a session's container, under the same rule
    sessions.rs      sessions: cx.session(), who controls each, the live view (its card, window and socket)
    channel.rs       cx.model: declared purposes on the model channel, one audit row a call
    deferred.rs      deferred work and the supervisor (§10)
    shown.rs         a show action's summary (§7)
    text.rs          outside markup made plain text (strip_tags, cut): two features read markup
    commands.rs      the operator's generic surface (§11)
    seams/           secrets (Infisical), model (the router), ntfy, webui (Open WebUI as the owner),
                     runtime (the agents' runtimes), executor, keys; db is data.rs
    ports.rs         the listeners (§14)
    testing/         the Postgres harness, the test feature, the conformance walk (§13)
  features/
    mod.rs           REGISTRY: the one list of features
    <id>/            one folder each: mod.rs is its declaration
```

A feature's folder holds, as it needs them: `mod.rs` (the declaration),
`actions.rs`, `store.rs` (its statements), `client.rs` (its seam),
`cards.rs`, `schema.sql`. Nothing in `core/` names a feature; nothing
in `features/<a>/` names `features/<b>/` except through what `<b>`
declares as its interface (d1, d2).

## 2. The declaration

One `static` per feature. Everything the core does for a feature it
learns from here; no other table lists features (d10).

```rust
pub struct Feature {
    pub id: &'static str,              // "memory": folder, tool namespace, command
    pub about: Words,                  // what agents are told the tools are for
    pub actions: &'static [Action],
    pub cards: &'static [CardDecl],
    pub hooks: Hooks,
    pub knows: Option<&'static dyn Knows>, // it keeps the person's contacts and says which addresses are among them, for the core (ADR 0084)
    pub schema: Schema,                // its SQL steps and owner-scoped tables (§5)
    pub outside: &'static [Outside],   // each outside service it reaches: its hosts, its reply limit
    pub credentials: &'static [Credential], // name, whose (Person | Install), kind (Key | SiteLogin)
    pub purposes: &'static [&'static Purpose], // its purposes on the model channel
    pub searchable: &'static [Kind],   // the kinds it puts in the index
    pub searches: Searches,            // Own | Every: which kinds its search reads
    pub files: Option<&'static dyn FileSource>, // files it can provide (§9)
    pub shelf: bool,                   // it reaches the person's stored files (§9)
    pub deferred: &'static [Deferred], // kinds of deferred work (§10)
    pub runs: Option<&'static dyn RunSource>, // what it makes due for the scheduler (§6)
    pub settings: &'static [Setting],  // its own settings: key, words, default, bounds
    pub session: Option<&'static Session>, // the session it opens for an agent (§7a)
    pub test_only: bool,
    #[cfg(test)]
    pub seed: Option<&'static dyn Seed>, // test builds only: the walk's data and ids (§13)
}
```

`Setting { key, about, default, min, max }` is a number;
`cx.settings.given(key)` reads the operator's value alone (`None` when
unset or out of bounds), for a setting with no meaningful default (the
household's home). The operator's
section (`[gateway.features.<id>]`, the kernel's `Settings::features`)
is checked against the declarations by `declare::check_settings`
(an undeclared key, a value that isn't a number within its bounds);
`cx.settings.get(key)` reads a value within bounds, else the default.

The guide for a feature's author is `feature.md`.

`Schema { steps: &[SchemaStep { n, sql }], owner_tables: &[&str],
grants: &[Rights { on, rights }] }`. `grants` is exactly what the
gateway's role may do to each object (`"TABLE notes"`,
`"SELECT, INSERT, UPDATE, DELETE"`); nothing is granted unless named, so
a declaration may ask for less than DELETE (the core's own `asks` and
`standing_rules` have none, and `audit` only INSERT). The core's own
tables are a `Schema` too (`core/tables.rs`), applied the same way.
`Outside { component, hosts, reply_max, secs }` names the outside
service by its component name (one feature's only: one module per
component, which the walk checks); `hosts` is `At(address)` (an adopted
service at one address: the declared one, or the operator's for that
component, `[outside] <component> = "http://…"` in `gateway.toml`,
checked at start by `declare::check_addresses`; a test's world puts
every one on a closed port until the test puts its fake there) or
`Public` (any host whose every address is public). `Credential { name, whose, kind }`: a person's
own (`Whose::Person`) or the install's (`Install`, the operator's: no
card sets one), one value (`Key`), a site's login per host
(`SiteLogin`) or a person's grant at an authority (`Grant { authority,
scopes, service, services }`, specs/039 contracts/grant.md: at most one a
feature, a person's only, obtained and kept by the core, reached by a
feature only as `cx.mcp` or `cx.rest`; `services` is what the person's
client must have turned on for the feature at the authority, and the
authority's own `setup` is how a client is made there, both drawn by
the connect card, specs/096 contracts/connect-card.md), and for an install's key that is a service's own admin
password, `rotate` (`Option<Rotate>`): how its new value is set in the
service, through the feature's seam, with the current one; the core runs
it for the install (owner `sesh`, no person's rows) on
`POST /admin/credentials/<feature>/<name>` (`sesh secret rotate`),
audited before and after with the name, never the value, and only for a
value of the generated shape. No feature may be called `core` or
`rules` (the core's own cards, deferred work and commands use them). `Hooks` is §12's closed list.

`Words` is fixed text (`&'static str`, or a fixed template with typed
slots), as in ADR 0041. Every word a person or an agent reads that a
feature supplies is `Words`: an action's description, an approval's
question and buttons, a card's labels, a command's help. A test prints
them all, feature by feature, for review.

## 3. An action

```rust
pub struct Action {
    pub id: &'static str,              // "forget"
    pub about: Words,
    pub does: Does,
    pub surfaces: Surfaces,            // tool, command; cards name actions themselves
    pub run: Run,                      // typed!(actions::forget): the handler and its arguments' type
}

pub struct Run {                       // made by `typed!` from one typed function
    pub schema: fn() -> Result<Value, String>, // derived from the type, in the subset
    pub take: fn(&Value) -> Result<(), Problem>, // the arguments deserialise into the type
    pub handler: Handler,              // deserialises, then async fn(&mut Cx, Args) -> Result<Outcome, Refusal>
}

pub enum Does {                        // not `Effect`: that is §7's
    Read,
    Change(Change),
}

pub struct Change {
    pub scope: &'static [ScopeField],  // standing rules' fields (policy::ScopeField)
    pub ask: Ask,                      // Never | Always(Prompt) | PerCall(Prompt, Gate) | RuleIf(Prompt, Gate) | Reading(Prompt, Asks)
    pub standing: bool,                // Always allow / Always deny offered
    pub repeat_safe: bool,
    pub confirms: bool,                // its reply shows it took effect
    pub done: Words,                   // "added"
    pub check: Option<Check>,          // checked!(f): before the gate, read-only
    pub counts: bool,                  // a change made; false: sesh's own record of the run
    pub in_job: InJob,                 // Bound | Reads | Note | Listed (specs/100: listed, not made, in a job's do step)
}

pub struct Prompt {
    pub question: Words,               // short: the card's heading ("Start this schedule?")
    pub note: Option<Words>,           // what to know before answering: a quiet line under it
    pub yes: Words, pub no: Words,
    pub fields: &'static [KeyField],   // KeyField { arg, label, kind: Shows }: shown first, each as what it is
    pub choices: &'static [Choice],    // only the person's: Choice { key, label, kind: PostIn | Flag { from } }
    pub about: Option<About>,          // about!(f): what the call is about, from the owner's rows
    pub samples: &'static [Sample],    // its pictures: Sample { name, args, about, here, files }
}
```

An ask's **fields** (`Prompt::fields`) each declare what they are
(`KeyField::kind: Shows`, code, never from an agent's text), and the
core draws each as that on the ask's card: `Line` (a line of text),
`Quote` (the request an agent will be given, quoted whole), `Address`
(every non-ASCII character flagged), `Site` (a web address or host: the
site, its validated host first, the whole address under it), `File` (a
file reference: the core resolves it from `file_refs` for the asking
agent and draws the file, its type's icon, name, type and size, never
the reference), the parts of one schedule (`Name`, `Every`, `At`,
`Days`, `Until`, or `Runs` already in words: drawn as one schedule, its
name and "Fridays at 07:30 · until 31 December 2026") and `Internal`
(an element's number, an id, a file's name given again: only under
"Exactly what will be done"). `Described::kind` and
`SampleAbout::kind` are the same `Shows`. "Exactly what will be done"
lists every argument raw and whole, under its label or, undeclared,
its raw name as code; an undeclared argument still opens it with a
notice. So every argument is on the card, and an internal one only
there.

An ask's **samples** (`Prompt::samples`, at least one) are invented
calls of the action, fixed data with no household data and nothing
secret-shaped: `name` (`[a-z0-9-]`, once per action), `args` (`fn() ->
Value`, a call the action's input takes), `about` (`SampleAbout { label,
value, kind }`: what `Prompt::about` would read, rows exactly when the
prompt has an `about`), `here` (made in a stored chat, so a `PostIn`
choice offers "This chat"; only with such a choice) and `files`
(`SampleFile { name, mime, size }`: what each `Shows::File` field its
call fills would resolve to, one each, or one an element where the
field holds a list of references: specs/041). The gallery
(`cards::shots`) draws each as the ask's pending card,
`<feature>/ask-<action>-<name>` (`cards::sample_ask`: the agent Robin,
expiring an hour after the screenshots' "now"), and the ask's settled
states once, from the registry's first sample, as `core/ask-done`,
`-declined` and `-expired`. The walk refuses an action that may ask
without a sample, a badly named one, a call its input refuses, an
`about` unlike its prompt, files unlike its file fields, a `here` no
choice offers, and a sample
whose card doesn't draw safely with hostile text in every outside place
(every string argument, an extra argument named by it, the agent's
names, what it is about). So a new action that asks can't land without
its picture.

An ask's **about** (`Prompt::about`, made by `about!(f)` from a
function of the handler's arguments' type) is read when its card is
drawn, as the person, in a transaction of theirs that is always rolled
back: rows of `Described { label, value, kind }` (at most `ABOUT_MAX`),
the feature's fixed label over a stored value drawn as outside text,
first in the card's summary. A call that names a thing by its id
(`schedule.cancel`) is so asked about the thing as stored, never as
the agent describes it; a value is never the question, a label or a
button. Unread, the card says so.

An ask's **choices** (at most three) are what only the person decides
while answering: the ask's card draws them, the yes sends them, the
core checks each against the prompt (a `PostIn` offers "this chat",
when the ask was made in a stored chat, and the main chat; a `Flag`
starts from a boolean argument) and stores them with the ask, and the
stored call's handler reads them as `cx.chosen` (`Chosen::post_in`,
`flag`), never from its arguments; `cx.chosen` is `Some` (empty when
the prompt offers none) for every stored call of the person's yes, and
`cx.on_yes()` says so. An action with choices offers no
standing rule (the walk refuses it): a rule would allow it with nothing
chosen. `schedule.propose` is the first. `counts: false` marks a change
to sesh's own record of the run it is called in (`schedule.nothing`): its entry is kept as a read, so a status line never
lists it as a change made and it is never "already made".

An action's arguments are a Rust type (`core::input::Args`:
`Deserialize + JsonSchema`, `#[serde(deny_unknown_fields)]`, each
string, number and list bounded with `#[schemars(length(..))]` or
`range(..)`; `NoArgs` for none). Its handler takes that type, and
`typed!(path)` makes the `Run` from the one function: the schema the
agent and the operator see is derived from the type (schemars, every
sub-schema inline) and put in the subset the gateway checks (`type`,
`properties`, `required`, `minLength`, `maxLength`, `minimum`, `maximum`,
`items`, `maxItems`, `enum`, `description`; `$schema`, `title`,
`format`, `default`, `additionalProperties` and an optional value's
`null` dropped; anything else refused, naming where, so the walk fails).
One list of types is held, of plain values only: `input::Cell` (text, a
number or true/false: a spreadsheet's cell), each value checked as its
own type.
The kernel checks the arguments against the schema and then
deserialises them into the type, both at step 3, before the gate and
the handler. One type, so the two cannot disagree. `Gate` is `fn(&Value) -> bool`: it reads the
arguments alone, and the kernel calls it only for an agent's call.
`Asks` (`asks!(f)`, `f` of the handler's arguments' type returning
`Result<bool, Refusal>`) decides the same from what the owner's rows
(or the feature's own seam) say, read like a `check`, in a transaction
of the owner's that is always rolled back: `browser.login` asks only
for a site's first login with a stored login. Its refusal is a check's:
audited, nobody asked. What the person must see to answer is in the
arguments, never read by the gate alone (`browser.submit` names the
site and the button; the handler runs only if the live page still shows
them), so a call's identity is what was shown.
`ScopeField { name, kind, source }` is the core's (`core/policy.rs`):
a kind is `Host` (exactly, or `*.host` for it and its subdomains),
`Exact` or `Address` (one plain mail address, compared whole and never
widened); a source is an argument, a URL argument's host, a bare host
argument, or `Lists` (every element of several list arguments: a call
is covered only when each is in the rule). The address kind returned
with `google_mail` (ADR 0045 d15, amending d29).

A change's `check` (`checked!(f)`, `f` taking the handler's arguments'
type and returning `Result<(), Refusal>`) is run for an agent's call
before the gate, in a transaction of the owner's that is always rolled
back: a call that could never run (a bad address, a duplicate, a
bound reached) is refused before anyone is asked, audited with one row
whose reason begins "refused before anyone was asked" and no attempt
(L-APR-057). A person's and the operator's calls are not checked first;
the handler checks again when it runs, as it does for an approved
call. `news.add` is the first.

A `Change` cannot be declared without its scope, its ask and whether
it confirms. That replaces `effects()`, `policies()`, `CONFIRMS`,
`APPROVAL_DISPLAY`, `WORDS` and `may_ask()` and the tests that held
them together.

`Surfaces` says where an action is offered: as a tool (and in which
kinds of run: any, or a chat's run only), and as a command (its
arguments and how its result is printed):
`Surfaces { tool: Option<ToolIn>, command: Option<Print> }`. A card's button names an
action by id (§8). One handler serves all three.

## 4. The kernel

```rust
pub enum Actor {
    Agent { agent: AgentId, run: RunId },
    Person { owner: Owner, via: Grant },  // a card or a page
    Operator { owner: Owner },            // the admin token, for the owner named
    Core { owner: Owner },                // a hook, deferred work, the scheduler
}
```

`Kernel::act(&Authorised, feature, action, args) -> Result<Outcome,
Refused>` is the only way an action runs. An `Authorised` wraps an
`Actor` and is made only by the kernel: `Kernel::agent(token, run)`
(through the `Directory` the kernel is given, the agents and users
files), `Kernel::operator(admin_token, owner)` (an agent's token in its
place is refused and audited against that agent), and, inside the core
only, `Kernel::person` (once a grant is checked), `Kernel::core` and
`Kernel::agent_in(agent, run)` (once `/call` checked an execution's
capability, §14).
`Refused { status, message }` is the kernel's answer to a surface. In
order:

1. **Authorise the actor.** An agent: its execution's capability and
   its executor's address. A person: the grant, bound to that owner and
   that card. The operator: the admin token, on the admin port only.
2. **Derive the owner.** From the agent's token, or the grant; an
   operator's command names one, checked against the users file. Never
   from `args`.
3. **Find the action; validate `args`** against its schema. An unknown
   argument is refused. An agent acts only in a run of its own that is
   in progress (§6): any other run id is refused. A change offered as a
   tool in a chat's run only (`ToolIn::ChatRun`) is refused in any other
   run; a read never is (d20), and the conformance walk refuses a read
   declared `ChatRun`. The granted features' before-a-call hooks (§12)
   may answer a call "already done" here, with one audit row, an entry
   `repeated` and no attempt. In a job's run, a change an earlier run
   of the job made is answered "already done" the same way (§6).
4. **Gate**, only when the actor is an agent and the action is a
   change (d5), after its `check` if it declares one (a refusal there is
   audited and nobody is asked), and only if it asks for these
   arguments: an earlier identical ask
   (still waiting, running, or its outcome collected once), then the
   owner's standing rules (deny, then the most specific allow; asks if
   they can't be read), then a new ask, within the agent's limits. The
   new ask is audited first, stored with the exact call and the hash of
   its secret, and handed to the approval channel (`AskChannel`, the
   only holder of the secret; delivering it as a card and a
   notification is §7's). The ask's card is put on the run at once, so
   a chat's reply shows it while the call holds. The call then holds up
   to `Settings::hold`:
   answered in that time it returns the outcome; not, its result says
   the person is being asked and carries `Effect::Ask`. A call's
   identity is the agent, the action and the canonical arguments, not
   the run.
5. **Record the intent** of a change in the audit log, on the audit's
   own connection, not the action's transaction. If that write fails,
   stop: nothing has happened.
6. **Open the transaction** bound to the owner (§5) and run the
   handler with its `Cx`.
7. **Commit**, then deliver the outcome's effects (§7). A handler's
   error rolls the transaction back; its effects are dropped. An agent's
   call that went through has its entry in the run's record written in
   this same transaction, so a change and its entry stand or fall
   together.
8. **Record the outcome** in the audit log, and in the run's record
   when the call didn't go through (§6). A summary of the arguments,
   never content.

The audit rows are the core's for every actor. A handler cannot write
one, skip one, or run without one. Every refusal is one row with a
fixed reason.

The person answers an ask with `Kernel::answer(id, secret, Answer)`:
`Yes`, `No`, or `AlwaysAllow`/`AlwaysDeny` with a scope taken from the
ask's own offer. The answer is an `Actor::Person` of the ask's owner and
audited as theirs; a standing rule is saved and audited before the
decision; the decision is a compare-and-set held open until its row is
written, so only one wins and none stands unaudited. A yes runs the
stored call at once through steps 2 to 8 as the agent that asked, in
its run, under the ask's id; it runs only if the agent's owner is still
the ask's. Standing rules are otherwise made, revoked and listed only
by a person or the operator (`Kernel::make_rule`, `revoke_rule`,
`rules`); a rule is never changed but to be revoked.
`Kernel::sweep` expires asks and erases uncollected outcomes;
`Kernel::recover` ends an interrupted stored call as unknown. An ask's
entry in the run that asked follows it: denied, expired, or the stored
call's outcome.

`Cx` is all a handler holds:

```rust
pub struct Cx<'a> {
    pub owner: &'a Owner,
    pub actor: &'a Actor,
    pub now: i64,                // the kernel's clock when it began
    pub run: Option<RunOf>,      // an agent's call's or a hook's run: id and kind
    pub agent: Option<AgentOf>,  // the calling agent, a hook's run's, or the one a card was put up for: id, display name
    pub rows: Rows<'a>,          // the transaction, bound to the owner (§5)
    pub settings: Section<'a>,   // its own declared settings only
    // each only if the feature declared it:
    pub outside: Http<'a>,       // its declared hosts, replies read under a limit
    pub secrets: Secrets<'a>,    // its declared credentials, for this owner
    pub model: Model<'a>,        // its declared purposes on the model channel
    pub index: Index<'a>,        // put / remove / search, its declared kinds
    pub files: Files<'a>,        // issue and resolve references
    // and to defer:
    pub later: Later<'a>,        // §10
}
```

`cx.agent_shown(id)` is the display name of one of the owner's agents
(a card's history names who changed something). Every handle is present and narrowed to the
declaration: an undeclared host, credential, purpose or kind is refused
(`Refusal::Invalid` or `Refusal::Outside`), so a feature that declared
none holds a handle that refuses everything. A handler's refusals are
`Invalid(Words)`, `NotFound`, `Conflict(Words)` (a bound is reached:
409), `Data(data::Error)`, `Unavailable(Words)`
(a service the core owns is down: 503) and `Outside(Words)` (an outside
service failed or answered over its limit: 502, audited as refused).
A handler emits effects by returning them in its `Outcome`; there is no
`effects` handle.

- `cx.secrets.get(name)`, `login(name, host)`, `logins(name)`,
  `forget(name, host)`: read a declared credential for this owner (a
  person's own, or the install's), list the hosts a site-login
  credential holds a login for (the core's `site_logins`: host, when, by
  whom; never a login), forget a person's own (and its site's row).
  Storing is the credential card's alone, which records the site. Where a value is kept is the core's rule
  (`credentials::store_key`: `FEATURE__NAME`, `__P<digest of owner>`,
  `__S<digest of owner and host>`). A value is a `SecretValue`: no
  `Display`, its debug form shows nothing. An install's credential that
  `sesh up` generates for a service it sets up (Miniflux's and
  Paperless's admin passwords) is given in the gateway's environment
  as `SESH_CREDENTIAL_<FEATURE>__<NAME>` and read, through the same
  seam, before the store (`seams::secrets::Given`); only an install's
  key is taken there, never a person's.
- `cx.outside.call(component, path, query, Req)`: a request for `path`
  (from `/`, under the service's address and its path) on a service
  declared `At`: a GET, a POST when `Req` carries a JSON body or a
  multipart form (`Part::Text`, `Part::File`), or `Req::method`'s
  (`Put`, `Patch`, `Delete`), with a bearer token, a key header or basic
  authentication from a `SecretValue`; the query's values encoded by the core so none becomes another
  parameter; a path with a dot segment (literal or encoded), a query, a
  fragment or a backslash is refused unsent. `cx.outside.get(url, Req)`
  / `send`: an `At` service's exact origin, or, for `Public`, any host
  whose every address is public, the client connecting to those only.
  Either way: no redirect, no proxy, the User-Agent `sesh`; the reply
  read whole under `reply_max` (`outside::read`), refused, never cut;
  `Reply::success()`, `text()` and `json()` read it. A failure names the
  component and how it failed, never an address, a key or content.
- `cx.model.call(&PURPOSE, Content)`: only a declared purpose, for this
  owner; no tools; `Untrusted` text or numbers back; a background
  purpose waits while any chat's run is in progress; one audit row a
  call (actor `core`, feature `model`, action the purpose) with counts.
- `cx.index`: §9a. `cx.files`: §9.

No handle gives a raw connection, the audit writer, another owner's
rows, another feature's tables, or an HTTP client for an undeclared
host. No model or outside call (`cx.model`, `cx.outside`, or a search
by meaning) is made while the handler holds rows it has changed: `Rows`
marks any statement that may write, and a debug build panics on such a
call (`cx::not_holding`). Make the call first, then write.

## 5. Data

- **One pool**, in `core/data`, the only code that connects (the seam
  to Postgres). `tokio-postgres` with a small pool; rows are read by
  column name into a feature's own structs. No ORM (d17).
- **One transaction per action**, opened by the kernel.
- **The owner is enforced by Postgres.** Every feature table has an
  `owner` column and row-level security, forced, with one policy the
  core writes (`data::owner_policy_sql`), `sesh_owner`, for all
  commands, `USING` and `WITH CHECK` both:
  `owner = NULLIF(current_setting('sesh.owner', true), '') OR
  current_setting('sesh.all_owners', true) = 'on'`. The `NULLIF`
  matters: once a session has set `sesh.owner`, Postgres reads it back
  as `''` after the transaction, so a transaction with no owner would
  otherwise see rows whose owner is `''`; with it, no owner admits
  nothing. Beginning a transaction takes a `Scope`: the kernel sets
  `sesh.owner` with `set_config(..., true)` (transaction-local, the
  same as `SET LOCAL`, with a parameter) when it opens the transaction.
  A statement that forgets its `WHERE owner =` still sees one owner's
  rows. The gateway's role owns no table and cannot bypass the policy.
  A feature's `owner` column defaults to
  `NULLIF(current_setting('sesh.owner', true), '')`, so its statements
  never name an owner, not even to insert.
- **What a feature holds** is `Rows`: `query`, `query_opt`,
  `query_one`, `execute`, and `all::<T>` / `opt::<T>` for a feature's
  `FromRow` structs, read by column name (`data::col`). No way to the
  client or the transaction. `data::Error` keeps only the SQLSTATE and
  a fixed word for its class, never the database's message or detail.
- **Work across owners** (a sweep, the scheduler finding what is due)
  is the core's only: `Actor::Core` may open a transaction marked for
  all owners (`Scope::all_owners`, `pub(in crate::core)`), which the
  policy's second clause admits. No feature handler
  receives one; a hook or deferred handler is called once per owner.
- **Schema.** `sesh-gateway schema` prints the core's own schema under
  `core` and each feature's under `features`, each with its steps, its
  owner tables and its grants. A feature's `schema` is its numbered steps of SQL, in
  its folder. It is one fresh definition: there is no earlier
  schema to step from (d30). The gateway cannot change its own schema (its grants are
  narrow on purpose), so `sesh up` still applies it, as the database's
  superuser: it asks the gateway image for the steps
  (`sesh-gateway schema`, printed from the declarations as JSON:
  `{"core": {"id": "core", …}, "features": [{"id", "steps": [{"n", "sql"}], "owner_tables",
  "grants": [{"on", "rights"}], "rights"}]}`, where `rights` is the
  row-level-security statements and the grants to the gateway's role,
  `declare::rights_sql`, which the test databases apply too). `sesh up`
  records each step it applies in `schema_steps` (part, number), applies
  only the steps not recorded, once each, backing up first when an
  existing database has any due, gives every part's rights each time,
  and refuses a database holding a step the image doesn't know (data
  newer than this sesh) or one from before this schema. The CLI holds
  no feature's SQL, table or name: `sesh-gateway features` prints the
  features served and the test-only ones, which `sesh agent add
  --features` checks against; those whose results carry words they
  didn't write (`adversarial`, each with its eval task); and the outside
  services they reach at one address (`outside`), which the eval points
  at its fakes.
- **No in-memory twins.** Every store is written once. The eval's stack
  has its own Postgres (in memory, made fresh each run): `sesh eval`
  makes the gateway's role and database there and applies every step
  of `sesh-gateway schema` and every part's rights, then reads the
  audit log as the admin.

## 6. Runs

`gw/core/runs/`.

```rust
pub struct Run {
    pub id: RunId, pub owner: Owner, pub agent: AgentId,
    pub started_by: StartedBy,   // Chat{chat: Option<_>} | Schedule{id} | Job{id} | Answer{ask}
    pub source_kind: SourceKind, // Chat | Schedule | Job: an answer's run has its first run's
    pub source: String,          // the chat's, schedule's or job's id
    pub feature: Option<String>, // the feature whose source made it due
    pub chat: Option<String>, pub follows: Option<RunId>,
    pub state: RunState,         // Queued | Running | Ended(End)
    …
}
pub enum End { Finished, Waiting(AskId), Limit, Failed, Cancelled }

pub trait RunSource: Sync {      // a feature's, in its declaration (`Feature::runs`)
    fn due(&self, cx, now) -> Vec<Due>;                     // what is due for cx.owner
    fn resume(&self, cx, kind, id) -> Option<Due>;          // a follow-up's request again
    fn ended(&self, cx, Ended) -> Posting;                  // Post | PostWith(CardRef) | PostRinging(CardRef) | Nothing
    fn named(&self, cx, kind, id) -> Option<String>;        // its name, for an ask its run made (specs/091)
}
// What a source may ask of the core through its Cx (never an agent's):
//   cx.waiting(run) -> Waits { No, Pending, Answered, Settled }  // what a run that ended waiting waits on now
//   cx.cancel_runs(kind, id)        // its runs of that schedule or job end cancelled, their asks withdrawn
//                                   // (an agent's call only as the stored call of the person's yes)
//   cx.tell(Tell { agent, chat, words, card, notify })  // a note in the person's chat, posted by the core
//   cx.record_status(kind, id) -> Status  // every run of it, from the record alone
//   cx.owner_linked(), cx.time_zone()
pub struct Due { kind: Background, id, agent, words: Words, request: String, chat: Option<String> }

pub trait Runtime { fn run(&self, &RunRequest) -> Result<Reply, RuntimeFailed>; } // the agent's runtime
pub struct RunRequest { run, owner, agent, identity, words, request, so_far, notices, context }
pub trait Chats { fn post(&self, &Post) -> Result<Posted, PostFailed>; }          // Open WebUI
pub struct Post { owner, agent, chat: Option<String>, text, effects, embeds, files, title }
pub enum PostFailed { Gone, KeyRefused, Down }
```

- The core starts every run: the relay for a chat
  (`Kernel::start_chat`, `end_chat`), the scheduler (`Scheduler::tick`)
  for the other three. An agent's call is accepted only in a run of
  that agent in progress; `Kernel::cancel_run` ends one, withdraws its
  unanswered asks and drops its effects.
- **One run of an agent at a time.** `start_chat` refuses (409) while
  the agent has a background run in progress (the relay waits for it,
  up to `run_secs`), the scheduler starts none beside any run (both
  check under an advisory lock on the agent), and the relay forwards one
  chat of an agent at a time. So a call belongs to the agent's one run
  in progress (`Kernel::run_in_progress`), and no audit row is
  ambiguous between a chat and a background run.
- **The scheduler** asks each feature's `RunSource` once per owner, as
  `Actor::Core`, and starts the follow-up runs answers queued first. One
  background run at a time per agent, never while that agent has any run
  in progress (a chat's included); agents run side by side. A run is
  started only for an agent that is still its owner's and granted the
  feature: otherwise it ends `Failed` (`Why::AgentGone`), the runtime is
  not called and the source is told. Each run is audited before and
  after with ids only. The runtime is given the identity block, the
  source's (or the core's) fixed words, the request and "what you have
  done so far" as untrusted content, and the agent's notices. A run
  past `Settings::run_secs` ends `Limit`. `Scheduler::recover`, at
  start-up, ends every run a restart cut off as failed (`Interrupted`),
  tells the sources, and never runs one again; when only the
  scheduler's job restarts, only background runs are ended.
- **The record** (`run_entries`): one entry per call of an agent in a
  run: feature, action, read or change, outcome (`done`, `refused`,
  `failed`, `asked`, `repeated`, `denied`, `expired`, `unknown`),
  whether it confirms, a digest of a change, the ask's id for an
  `asked` entry, and a summary of at most 500 characters for the
  owner's activity. Never in the audit log, a log or a notification.
- A chat's run is recorded like any other. Its entries carry no
  summary: the person saw the chat.
- **The gate's record** (`run_calls`, specs/093, ADR 0089 d1, d2): one
  row per tool call an agent makes in a run, written by the agent's
  surface (§14), never by a feature: the registry's ids (empty for a
  name that is no tool's), whether it reads, whether it counts against
  the sitting, a hash of the tool and its arguments, the gate's label
  (`failed`, `empty`, `cut`, `repeat`, `asked`, `none`, or `closed`
  for a call answered and not made; null while the call is under way),
  a hash of the result, whether this call closed the sitting by
  repeating, and the first 600 characters of the result (`held`) for a
  background run, and for a chat's run of an agent granted a feature
  that takes long work. No argument is kept, and a refusal's words
  never are. The rows go with their run.
- The check that a job already made a change reads the record
  (kernel, step 3; never for a read or a `repeat_safe` change). A
  job's next run and an answer's run are told what was done so far,
  from the record (`status::so_far`), bounded, under the core's
  untrusted header.
- A background run that ends with an unanswered ask ends
  `Waiting(ask)`; with no ask but a login card it delivered (a
  `NeedCredential`), `Waiting("login:<feature>/<host>")`. The person
  saving that login on its card queues the run's follow-up as a yes
  does (d19); declining it settles the run (`waiting_on = 'declined'`)
  and starts nothing. A source learns which with `cx.waiting(run)`: a
  job waiting on a declined or expired ask carries on by itself.
- A source's notes (`cx.tell`): its fixed words and one of its cards, in
  the core's `notes` table, posted after the results by the same path
  (the chat, else the main chat; in order; held while the chat can't be
  reached), the text erased once posted, and `Notification::Noted` (who
  and where, nothing else) when asked. A schedule's end, its extension's
  offer and its pause are notes; a job stopped at a limit is one.
- A job's posted status covers every run of the job (the record of
  all its runs); any other run's, that run's.
- `Posting::PostWith(card)` puts the source's card first among what
  rides on the result (a schedule's card about that schedule).
  `PostRinging(card)` does the same, and its `Posted` notification rings
  through the person's quiet hours (`runs.rings`): the source says so
  only for what the person let notify them then (a schedule's own
  choice, made with their yes and changed on its card).
- A run's end state and its status line (`Status`: what was made,
  confirmed or submitted, what waits, what was not made and why) come
  from the record alone, never from the agent's reply.
- **Posting** a background run's result into the owner's chat is the
  core's (`Chats`, the seam to Open WebUI): the status line, then the
  reply, with the run's deliveries attached, when the source says
  `Posting::Post` (a chat's follow-up always posts). A result waits in
  its row until posted, oldest first; a person whose chat can't be
  reached keeps theirs, in order, with no notification meanwhile; a
  chat that is gone or not the owner's gives way to the main chat.
  The main chat is the core's (`main_chats`, one a person and agent):
  a post with no chat makes one (`Post.chat = None`: made in the
  owner's account and pinned) and the core keeps its id; one Open WebUI
  says is gone is made again. The run's cards ride as `Post.embeds`,
  addresses with a grant issued then (`Settings::cards_base`), never in
  the text. Posted, the text is erased (a check constraint) and the
  owner is notified who posted where.
- `Kernel::prune_runs` deletes ended runs past `runs_keep_days` with
  their records, never one in progress, queued, or waiting to post.
- Tables: `runs`, `run_entries` and `run_calls` are the core's; `jobs` and
  `schedules` belong to their features. They are defined fresh (d30):
  nothing is renamed or migrated.

## 7. Effects and notices

```rust
pub struct Outcome {
    pub result: Value, pub effects: Vec<Effect>,
    pub said: Option<Words>,   // a card's words for the person who pressed it (`Outcome::saying`)
    pub told: Vec<Words>,      // the core's: what it did with the effects
    pub notices: Vec<Words>,   // the core's: news since the agent last heard
}
// A handler's error: Refusal::{Invalid(Words), NotFound, Data(data::Error)}.

pub enum Effect {
    // informing: never blocks
    Show(CardRef),          // a card of this feature, for this owner
    Note(CardRef),          // a small card under the reply; about one thing too
    Attach(FileRef),
    Notify(Notice),
    OpenSession(SessionRef),
    // asking: the work waits
    NeedCredential(Host),
    NeedGrant,              // the kernel's own: the connect card (specs/039)
    Ask(AskRef),            // the kernel's own, at the gate; never a handler's
}
```

- A handler returns effects; it never builds a card's address, issues
  a grant or touches the relay. A show action's result is
  `shown::summary(lists, fixed)`: at most `ROWS` rows, each text cut to
  `TEXT`, all within `CHARS`, what was left out counted, no field whose
  name could hold a secret, a login or an address. It adds no header:
  an agent's result is under the untrusted header already (§14).
- The core delivers them (`gw/core/effects.rs`): each becomes a
  `Delivery { kind, feature, key }` on the run's row (a card's declared
  id, `<card>/<about>` for a card about one thing (`CardRef::about`, an
  id), a file reference's id, a session's id, a validated host or an
  ask's id; never content or an address). `Kernel::card_address(owner,
  agent, &Delivery)` turns a card's delivery (a show, a note, an ask, a
  login) into a `CardLink { path, secret }`, issuing its grant then; the
  secret goes only in the address's fragment. In a chat's run the relay
  takes them for the reply (`Kernel::deliveries`); in a background run
  they ride on the message the core posts, or are dropped if it posts
  none (d20). A card is added once a run; informing ones within
  `Settings::per_reply`, asking ones always. A card the feature doesn't
  declare is not shown. A run that has ended takes nothing more (an
  approved stored call's effects reach the run that asked only while it
  is in progress).
- The core adds to the result what it did, in its own fixed words
  (`effects::words`: shown, shown with this run's result if it posts
  one, already shown, not shown past the limit, dropped: nobody is
  there, notified, asked for a login for a validated host). A feature
  supplies none of those words. An ask's words are the hold's note.
- Notifications go through `Notifier` and are a closed set:
  `Notification::Ask` (who asks, the action, the ask's id and its
  secret for the link's fragment), `Posted` (who posted, in which chat,
  and whether it rings in quiet hours)
  and `Said` (a feature's `Notify`, its fixed `Words`). Nothing an agent
  wrote, no request, result, name, title or site can be in one. The
  core's `notify::Limited` writes every word (the agent by its display
  name with its id; an ask's link is its card's address,
  `/c/core/ask/<id>#<secret>`; a post's is the chat's) and applies each
  person's settings (`notify_prefs`): quiet hours (local time, maybe
  past midnight) hold everything but an ask and a `Posted` that rings
  (`PostRinging`), and one notification says
  how many waited when they end (`Limited::release`, a supervised job);
  the results switch and the daily limit silence `Posted` only. An ask
  rings through quiet hours (held, it would expire unanswered). Only the
  person or the operator reads or sets the settings
  (`Kernel::notify_settings`, `set_notify_settings`, audited with no
  value); the card that sets them is the schedule feature's, through
  `cx.notify_settings()` and `cx.set_notify_settings()`, which refuse an
  agent (and a set from anyone but the person or the operator). The
  seam to ntfy (`seams/ntfy.rs`, `Publish`) sends one message with at
  most one `view` action.
- **An ask** is delivered as a card and a notification
  (`effects::NotifyAsks` is the `AskChannel`). The call holds
  briefly; unanswered, the result says the person is being asked and
  the run ends `Waiting`. Answered later with yes, the core runs the
  stored call and starts one follow-up run `StartedBy::Answer`, begun
  by what began the first and told what that run did from its record:
  a chat's posts in that chat; a job's is its next run; a schedule's
  finishes that run's work, unless a later run of the same schedule
  has started since, in which case nothing starts and the next run is
  told the outcome. A declined or expired ask starts nothing (d19).
- **A notice** is a line the core adds to an agent's next result, or to
  the request of its next run (`Started::notices`,
  `RunRequest::notices`), whichever comes first, once: an ask's outcome
  (delivering it, as collecting it by the identical call would), or
  that the person took over a session and gave it back
  (`Kernel::session_given_back`). Never what they did.

## 7a. Sessions and the egress port

`gw/core/sessions.rs`, `gw/core/egress.rs` (ADR 0043 d12, d13).

```rust
pub struct Session {                       // a feature's, in its declaration
    pub at: &'static str,                  // its container, `{agent}` replaced: "browser-{agent}:9222"
    pub icon: Icon, pub label: Words, pub noun: Words,
    pub screen: &'static dyn Screen,       // the feature's seam, for the live view
}
pub trait Screen: Sync {
    fn watch(&self, at) -> Option<Watching>;   // the latest picture and place; pictures and marks from now on
    fn unwatch(&self, at);
    fn input(&self, at, Input) -> Result<(), Words>; // refused in the feature's words, for the person
    // specs/126 (ADR 0119), each with a default:
    fn last(&self, at) -> Option<Last>;        // the session as it is now, taken now: Last { picture, place }
    fn close(&self, at);                       // put away: the person stopped it
    fn again(&self, at, address) -> Result<(), Words>; // the person asks for a kept address again
}
// Input (specs/049, ADR 0050 d4), a fixed set: Move | Down | Up (Left or
// Right, a count of 1 to 3, Mods) | Scroll (dx, dy) | Text | Key (one of
// 13, Mods) | Edit (SelectAll, Copy, Cut, Undo, Redo) | Back | Forward |
// Reload | Go(address). Mods: shift, alt, command (Ctrl, or the command
// key on a Mac). A point is a fraction of the picture.
// Mark, beside the pictures: Pointer { fx, fy, click } | Place(address).
// cx.session(): at() (the operator's `Settings::sessions` wins), egress()
// (the egress port as the container reaches it), refused() (hosts the port
// refused for the agent, once), wait() (while the person controls it;
// then the calling run's session is found or started, and a run whose
// session the person stopped is refused), opened() (Effect::OpenSession
// naming the run's live session; none for a call with no session).
```

- A session is a record (specs/126, ADR 0119): a row of `sessions`
  (its owner, agent, feature, run and chat; `live` or `ended`, and why:
  `finished`, `stopped`, `unwatched`, `restarted`, `lost`), written
  only by `core/sessions/life.rs`. Its id names it everywhere: the
  `OpenSession` delivery's key, the live grant's `about`
  (`<feature>/<session id>`) and what a socket serves. It starts on a
  run's first `wait()` and ends in one function, `Kernel::session_end`:
  when its run is over (the core's job `sessions`, every two seconds),
  when other work takes the container, on the person's "Stop", when the
  screen has nothing open, and at the gateway's start.
- As it ends the core asks `Screen::last` and keeps a picture (a JPEG
  of at most 1 MiB, on the gateway's volume under `Blobs::under
  ("sessions")`, 200 a person), the place's host as the site (a checked
  host name) and the place as the address (`http(s)`, at most 2048
  characters; never drawn, logged, audited or given to an agent). They
  go with the session's chat and its run.
- The card is drawn from the record: live, with "Open" and "Stop"; or
  ended, with the same frame, one `Block::State` line of the gateway's
  words (when, and the site) and "Start again" where an address is
  kept. An ended session's socket sends the kept picture as one binary
  message, then `{"type":"ended"}`, and closes; a live one's does the
  same when its session ends.
- "Stop" (`stop`, audited first as the person's, `live.stop`) ends the
  session as stopped and calls `Screen::close`; the same run's next
  call is refused in the gateway's words. "Start again" (`again`,
  through `Audit::step`, `live.again`) makes the session live again as
  the person's: nothing is loaded where the container is as the session
  left it, otherwise `Screen::again` opens the kept address and its
  refusal is the card's message. It answers the same session's card
  under a new grant. No run holds it: it ends on "Stop", when no window
  of it has been open for `Settings::session_unwatched`, or when the
  agent next takes the container.

- The live view is the core's own card, `/c/core/live/<grant>`, the one
  card with a script of its own (its stream, before the card script): a
  grant bound to the person, the agent and the session, moved on with
  each use (`Settings::live_secs` after the last). Its larger window,
  `…/control`, is never framed; both open `…/ws` with the secret first.
  An `OpenSession` delivery is that card (`Kernel::card_address`), added
  once a session, with no word on a later call.
- Control is the core's, in memory: the person takes over from the
  larger window only; input is passed on only while that window's grant
  has control; it returns when they give it back, the window closes or
  `Settings::takeover_max` passes. Meanwhile an agent's call waits up to
  `Settings::session_wait`, then is refused (409). Given back, the
  agent's next result carries the notice, never what was done.
- A mark reaches every window of the session as numbers
  (`pointer_message`); the place only the larger window, as one bounded
  line (`place_message`) it writes as its address field's value. The
  live view draws the pointer over the picture (its own few rules,
  `cards/model/live.css`); nothing is drawn in the session. A refused
  input is told to the window that sent it (`refused`), and to no other.
- Audited: watching, taking over, giving back, and the person's input as
  counts by kind (`click`, `scroll`, `text`, `key`, `edit`, `go`,
  `refused`); never typed text, a key, a point or an address.
- The egress port (`:7004`) is the one way out of a session's container:
  one listener an agent, on the gateway's alias on that agent's network
  (`ports::plan`). An HTTP proxy: `CONNECT` and absolute-form requests
  only, plain HTTP one request a connection; every host resolved once by
  the core's one rule (`outside::pinned`: each address public, or a test
  stack's allowed name's), connected to exactly what was checked; a
  refused host (403, "home network") is noted for the agent until
  `refused()` takes it. `Hosts::Public` uses the same `pinned`.

## 8. Cards

```rust
pub struct CardDecl {
    pub id: &'static str,                 // "list"
    pub icon: Icon, pub label: Words,
    pub lifetime: Lifetime,               // of its grant, in seconds
    pub draw: DrawFn,                     // async fn(&mut Cx, about: Option<String>) -> Result<Card, Refusal>
    pub buttons: &'static [Button],       // Button { verb, action, confirm }
    pub opens: &'static [Opens],          // Opens { verb, card }: another of its cards, in this one's place
    pub fixtures: fn(&Texts) -> Vec<Fixture>, // Texts::Plain for screenshots, Texts::Hostile(h) for the check
}
```

- The card model (blocks, `Words`, `Outside`, the one escape, the one
  style, the one script) is the core's (`core/cards/model/`) and is
  unchanged from ADR 0041 but for `Card::new(icon, label)`,
  `Target::Replace { path, to }` (an address prefix) and how a card
  reads: it names no kind.
- A card reads in one order: a quiet kind line (icon, label and, on an
  ask, who asks: `Card::by`, "Approval · Robin asks"), one heading (its
  question or title), its content, then its actions. Content is not a
  form: facts are `Block::Fields` of `Fact { label, value }` whose
  `Value` says what each is (outside text, lines, a `Quote`, a `Time`,
  a `File`, a `Site`, a `Schedule`), drawn with no box; a box is only
  for what the person types or chooses (`Form`, `Pick`). `Block::State`
  says where a thing stands with its icon; `Block::Call` is "Exactly
  what will be done". A `Buttons` block with a `Style::Main` action is
  the card's decision: set apart, full width and stacked on a phone,
  its expiry in words under it; a standing rule is folded away under
  "Or decide for calls like it".
- Every time on a card is in words a person says (`words::human`, one
  pure family: "today at 10:00", "Fridays at 07:30", "until 31 December
  2026", "in 15 minutes"), read against the card's `Clock` (now, the
  household's zone, the person's `dates` order; month-first writes a
  12-hour clock), which the core sets on every card it draws
  (`Kernel::clock_of`) and the gallery fixes (`cards::gallery_clock`:
  its "now" in Oslo). Where the zone is unknown a time is in UTC and
  says so, and the card script says it again in the browser's zone;
  never a raw weekday or an ISO date but where the person writes dates
  year first.
- The core serves every card: `/c/<feature>/<card>/<grant>` (the shell,
  which holds nothing of the card and not its secret), its `/state`
  (`{secret}`: calls `draw` as a read by the person in a transaction
  rolled back after, audited with the card's id and no content) and its
  `/act` (`{secret, action, …}`: runs the named button's action through
  the kernel, actor `Person`: no gate, audited before it acts, refused if
  the audit fails; the arguments are the ones the action declares, and
  `about` is the grant's, never the card's). A feature writes no route
  and no handler. `/theme.css` and `/card-icons.woff2` are served beside
  them (`cards::routes`).
- Who may frame: one middleware over the card routes
  (`routes::who_may_frame`): exactly the address of a declared card (or
  one of the core's) names the install's Open WebUI origins, each a bare
  origin, none set naming nothing; every other response is
  `frame-ancestors 'none'` and `X-Frame-Options: DENY`. A sandboxed
  frame's calls (origin `null`) get CORS for POST and `content-type`.
- Grants (`card_grants`): bound to one owner, one card and what it is
  about; the secret's SHA-256 only; expiry by the card's lifetime; a
  credential card's is one-use. Every bad grant gets one answer (403).
- A button names an action of its own feature (`Button::action`); one
  that can't be undone (`confirm`) is drawn `Style::Danger`: the card's
  two-tap confirm, not a gate. A button drawn `Target::Open` names one
  of `opens`: `/act` with its verb audits the person's opening, issues a
  grant for that card of the same feature, owner and agent, and answers
  `{replace: {address}}` (the secret in the fragment); the script goes
  there. A `Target::Toggle` button posts nothing. The conformance walk
  checks all of it, and that every drawn button is declared. What the
  action said (`Outcome::said`, else "Done.") is the answer's `message`.
- A person's full page is the same card in a larger shell (d3):
  `/p/<feature>/<card>/<grant>` serves the card's shell filling a page
  (`shell(.., full: true, ..)`), with its `/state` and `/act` beside it,
  opened by the same kind of grant; nothing frames it. The operator's
  `sesh card <feature> <card> <owner> [--about <id>]` asks
  `POST /admin/cards/<feature>/<card>` (`{owner, about?}`,
  `Kernel::issue_card`) for a grant bound to that owner and that card,
  with the card's lifetime, audited as the operator's before it is
  issued, and prints the page's address with the secret in the fragment
  only. The core's own cards are never issued so.
- An action run by the person (a card's button) or the operator (a
  command) whose outcome asks for a login (`NeedCredential`) gets the
  credential card for it: in the card's place for the person, its
  page's address (`/p/core/login/…#secret`) in the command's answer
  (`cards`) for the operator to hand them (`sesh browser add_login`).
- specs/039 adds two of the core's own cards: `/c/core/connect/<grant>`
  (a person's OAuth client typed once for every feature at that
  authority, specs/042, then their consent for the one feature in a window
  the gateway opens on its own address, `/grant/go/<nonce>`, ending at
  `/grant/back`; disconnecting) and `/c/core/confirm/<grant>` (an
  outside service's own question about one tool call: its message as
  `Outside`, the gateway's buttons, answered only by the person, after
  which the kernel runs the same change again). For a read nothing
  runs on the answer (specs/040): it goes, once, with the agent's next
  call of the same action with the same arguments, and the card offers
  "Always allow" when the service offers it for the tool and "Allow
  once" otherwise; an answer by resource, owner or audience is never
  drawn or sent. An ask whose approved
  call then needs either ends as `waiting` and its card gives way to
  that one (`Answered::Waits`).
- The core's own cards, at `/c/core/ask/<grant>`, `/c/core/live/<grant>`
  (§7a) and `/c/core/login/<grant>`: an ask's (the question, the prompt's fields
  under its labels, each drawn as what it is (§3), every argument raw in
  "Exactly what will be done" with the asking agent's id, any other
  argument there under its raw name and announced, yes, no, and always
  allow or deny where the action offers standing rules, folded away; it
  also opens with the ask's own id and secret, the
  notification's link) and the credential card for `NeedCredential` (a
  site's login typed, stored once under the feature's per-person
  site-login credential and recorded by host in `site_logins`, echoed
  nowhere, with a declining action and, when a login is stored, a
  forgetting one; the agent is told in its next result,
  `Sessions::say`).
- There is no alias for an older card address (d30).
- Fixtures are part of the declaration; the walk draws them, and every
  card from the person's rows, with hostile text.
- The gallery (`cards::shots(registry, texts)`, `gallery` with plain
  text, `gallery_page` one self-contained page a shot; the
  `card-gallery` example writes them): each feature's card fixtures,
  its asks' samples (§3) and, for a feature with a session, the live
  view (`sessions::fixtures`) in each state a person sees it: `live`
  (the agent at work), `live-waiting` (no picture yet), `live-taken-over`
  and `live-ended`. The gallery has no stream: a still carries what the
  stream would have put on the card (`sessions::Streamed`): the status
  line in the stream's own words (a test holds them to `STREAM_JS`)
  and a fixed SVG of shapes alone (`sessions::STILL`), embedded behind
  the card's empty image by the page, never in the card. The card
  check reads every shot with the status line in place, plain and with
  hostile text; two drawings are byte for byte the same.

## 9. File references

The core keeps a reference's id, owner, agent, expiry, name, type and
size, and which feature issued it with that feature's own key
(`file_refs`, under the owner policy; ids are 32 hex characters; they
expire with `Settings::ref_ttl_secs`). A feature that can provide files
declares a `FileSource`: `fn bytes(&self, cx: &mut Cx, key: &str) ->
BoxFuture<Result<Vec<u8>, Refusal>>`, called with a `Cx` of the issuing
feature for the reference's owner. `cx.files.issue(NewFile { key, name,
mime, size })` works only for an agent's call of a feature with a
source; `resolve(ref)` and `bytes(ref)` only for the agent it was
issued to, for its owner: any other reference answers as one that never
was. No `match` on sources anywhere. `own_key(ref)` is the issuing
feature's own key, for that feature only.

Where a person's own files are is the core's too (`core/refs.rs`, ADR
0043 d8, d9): in their chat app, Open WebUI, reached only as that person
with their own key through the core's seam (`seams/webui.rs`, the
`Shelf` trait; L-ISO-032, L-EGR-053: only a UUID goes into a path). A
feature that declares `shelf` lists, finds, stores, deletes and reads
them through `cx.files` (`stored`, `find_stored`, `in_chat`, `store`,
`delete_stored`, `stored_bytes`, `stored_text`), for its owner alone; a
call is an outside call (no write before it). A reference may name the
stored file it is (`NewFile::stored`); only such a reference is shown
when attached: `Kernel::attachments(owner, run)` turns a run's
`Effect::Attach` deliveries into the chat app's own file items (each
stored file once, the run's agent's references only), which the relay
sends after a chat's reply ends (`relay::files_event`) and a posted
result carries (`Post::files`). `files` is the feature that does the
rest (T020).

## 9a. The index

`gw/core/index/`: items (`index_items`) and passages (`index_passages`),
under the owner policy. A feature declares its kinds (`Kind { id, ttl,
read }`, unique across the registry); `cx.index.put(Put { kind, ref,
title, fields, body, ttl })`, `remove(kind, ref)` and `remove_all(kind)`
take only its own kinds, in the action's transaction; `held(kind)`
lists this owner's references of a kind with when each was put (to
bring the index in step); `search(question, Options)` reads its own
kinds or, with `Searches::Every`, every registered one, this owner's
only, leaving out the kinds `Options::leave_out` names (`library`'s
own working kind, which no agent's search reads). `status()` is this
owner's counts by kind of the kinds it reads and which models serve
them; `rebuild()` marks those passages to be embedded again (the
operator's `sesh library status|rebuild <owner>`). `Options::min_similarity` and `margin` are a feature's own
thresholds; none takes the setting's. The gateway parses the question
(`query::parse`). Words and phrases match at once; vectors are the
core's deferred work (kind `embed` of the core's own pseudo-feature,
one item an owner, one owner's passages a model call), never made in the
action. A passage records the model its vector came from and is
compared only under that model; `Kernel::index_rebuild` marks passages
to be embedded again while their vectors serve. `Kernel::index_tick`
(a supervised job) deletes expired items and adds the embedding work
for owners whose passages wait. `Kernel::index_status` is counts only.
The vector column names no size.

## 10. Deferred work and jobs

- A feature declares `Deferred { kind, at_most, handler }`. An action
  calls `cx.later.add(kind, id)`: a row in the core's `deferred` table,
  written in the action's transaction. The row holds the feature, the
  kind, the id (at most 128 letters, digits and `_.:-`, checked by the
  schema too) and the owner. Never content. Only a declared kind can
  be added; the same item waiting is added once.
- The core runs handlers after commit (`Kernel::run_deferred`, woken by
  the commit), each in its own transaction bound to that owner as
  `Actor::Core`, the row deleted with the work; `at_most` run at once
  for a kind. A failure waits `deferred_backoff_secs`, then twice as
  long each time; after `deferred_tries` the row is `stuck` and never
  tried again unless an action adds it anew. Rows a restart cut off are
  due again (`recover_deferred`): a handler must be safe to run twice.
- A feature's housekeeping hook (`Housekeeping { every_secs, run }`) is
  called on its timer once per owner (`Kernel::housekeep`).
- The core's own kinds run beside the features' (the index's `embed`,
  under the id `core`).
- One `Supervisor` starts every background job (`start_core_jobs`: the
  scheduler, the deferred runner, each housekeeping timer, the asks'
  sweep, the index's housekeeping, the expired grants' and file
  references' sweep, the runs' pruning, the audit log's retention), restarts one
  that ends or panics, and reports each job's state, restarts and how
  it last ended, and the stuck items by feature and kind
  (`Supervisor::report`), which one admin route will serve to
  `sesh doctor`.

## 11. Commands

- The gateway serves, on the admin port (`commands::router`):
  `GET /admin/commands` (every feature's actions offered as commands,
  with their input, help (`Words`), whether each is a change and its
  print form, and its cards), `POST /admin/commands/<feature>/<action>`
  with `{owner, args}` (run as `Operator` for that owner),
  `POST /admin/cards/<feature>/<card>` (a card's page for an owner,
  §8), `GET /admin/supervisor`
  (the supervisor's report), `GET /admin/model/check`,
  `GET /admin/secret-store`, `GET /admin/version` (the version and
  schema served) and `POST /admin/credentials/<feature>/<name>` (§2's
  `rotate`). Each needs the admin token
  (`Kernel::admin`); an agent's token is refused and audited.
- A test stack's gateway only (`Settings::test_stack`, set by
  `SESH_GATEWAY_TEST_FEATURES=1`: stub mode's relaxations and the
  eval): `POST /admin/test/chat` with `{agent, message}` starts a chat
  for the agent as the relay does (`Kernel::start_chat`, a temporary
  chat), audited as the operator's, and returns its run and the context
  the relay would add before the turn (`Kernel::before_turn`); `POST
  /admin/test/chat/end` with `{agent, run}` ends it as the relay does
  (`Kernel::end_chat`). The eval's harness plays both the chat app and
  the runtime with them, so an agent's `execute` has its run in
  progress; the stack tier's test-stack groups call an agent's tools the
  same way (`Stack::in_run`). For a job's sittings (specs/093 FR-057,
  FR-063) the eval also takes an agent's background runs in the
  runtime's place: `POST /admin/test/run` with `{agent}` makes one pass
  of the scheduler and answers the run it would send that agent's
  runtime, with its messages, or `{run: null}`; `POST
  /admin/test/run/end` with `{agent, run, reply}` gives the run its
  reply; `POST /admin/test/clock` with `{forward}` tells the gateway's
  time that many seconds later (a week at most), so a wait need not be
  waited out. Ending a test chat runs the features' after-turn hooks
  and answers what the turn showed. A household's gateway answers 404
  to all of them (ADR 0043 d32, ADR 0089, ledger L-ISO-090; the strict
  stack proves it).
- The core's own commands are listed and run in the same shape:
  `rules` (`list`, `allow`, `deny`, `revoke`; `sesh rules allow ana
  --action browser.submit --site shop.example --sends_to shop.example`), a person's standing
  rules made and revoked as the operator's, by the kernel's own rule
  calls, which audit each.
- `sesh <feature> <action> <owner> [--argument value]...` is one
  generic client (`sesh-cli/src/commands.rs`, clap's external
  subcommand): it asks for that list, checks the arguments (no
  undeclared one, each of its type, every required one), calls the
  action, and prints the result as `lines` or `json`. The CLI has no
  module, name or route for any one feature.
- The CLI's own commands (`init`, `up`, `down`, `doctor`, `backup`,
  `restore`, `audit`, `secret`, `user`, `agent`, `eval`) are not
  features and stay; `sesh card` is generic, like the client. `sesh
  policy`, `sesh credential` and every per-feature command are gone.
  `sesh doctor`'s gateway checks read the core's reports only
  (`supervisor`, `model-channel`, `secret-store`, `versions`); none names
  a feature.

## 12. Hooks

```rust
pub struct Hooks {
    pub before_turn: Option<BeforeTurn>,       // BeforeTurn { max_chars, run: fn(&mut Cx, Turn) -> Option<String> }
    pub before_call: Option<BeforeCallFn>,     // fn(&mut Cx, Call) -> Carry (On | AlreadyDone)
    pub after_call: Option<AfterCallFn>,       // fn(&mut Cx, Call, outcome word) -> Vec<Effect>
    pub session_start: Option<SessionStartFn>, // fn(&mut Cx, SessionRef) -> Vec<Effect>
    pub after_turn: Option<AfterTurnFn>,       // fn(&mut Cx, TurnEnded) -> Vec<Effect>
    pub housekeeping: Option<Housekeeping>,    // every N seconds, per owner
}
pub struct Turn { run, kind: TurnKind /* Chat | Background */, message, chat, attached } // message: the person's latest, bounded; chat: a chat's stored chat; attached: files were removed
pub struct Call { run, kind, feature, action, change, digest }            // never the arguments
pub struct TurnEnded { run, kind, mine: Vec<(action, outcome)> }          // its own entries of the record
// A hook's Cx carries the run (`cx.run`) and its agent (`cx.agent`): a
// feature that needs more than (action, outcome) keys its own rows by the
// run's id (memory's `memory_changes.run`).
```

The core calls each (`core/hooks.rs`) with a `Cx` of its feature as
`Actor::Core`, in a transaction bound to the run's owner (committed if
the hook succeeds), and only for the features the run's agent is
granted. The contracts are the core's, whatever a hook returns:

- **before a turn**: called by the relay for a chat's run (with the
  person's latest message, at most `MESSAGE_MAX` characters) and by the
  scheduler for a background run. Each text is cut to the hook's
  `max_chars` and to `TURN_MAX`, loses control characters and any
  imitation of the header, goes under `[<feature>]`, and all of it
  under `sesh_core::CONTEXT_HEADER` within `TURN_TOTAL`. The relay adds
  it after the identity block; the runtime calls no feature itself and
  only finds the block by its heading (`runtime/src/context.js`) to fit
  it into a quarter of the window.
- **before a call**: every agent call, after its arguments are checked
  and before the gate (§4 step 3). The first `AlreadyDone` wins; a hook
  that fails carries on.
- **after a call**: every agent call, with its outcome's word (`done`,
  `asked`, `repeated`, `refused`, `failed`).
- **session start**: when a run first delivers an `OpenSession` of the
  hook's feature.
- **after a turn**: the relay, before the reply's end; the scheduler,
  when the runtime has answered and before the run ends.
- The effects of the last three are delivered to the run like a call's,
  and only informing ones (`Show`, `Note`, `Attach`, `Notify`) of the
  hooking feature: an ask, a login, a session or a card it doesn't
  declare is dropped. The conformance walk calls every feature's hooks
  with hostile text and fails on anything past these contracts.

## 13. Tests

Five tiers (d23). The first three need a Postgres and no other
container: `make test-db` starts the pinned `pgvector` image the stack
uses (on `127.0.0.1:55432`; `SESH_TEST_PG` overrides the admin URL); a
test takes a fresh database from it (`testing::database`), with its
owner-scoped tables under the policy and granted to
`sesh_test_gateway`, a login that is not a superuser and has
`NOBYPASSRLS`.

- **kernel / core**: on `core/testing`'s test feature, `probe`, which
  has a read, a change that never asks, one that always asks, one that
  asks per call (with a standing rule's scope), one safe to repeat, one
  that adds deferred work, a read that shows cards, and a change for a
  chat's run only, each a tool and a command; a deferred kind, a
  housekeeping hook and a source of runs. `core/testing/world.rs` gives
  a kernel on a fresh database with two people, their agents and their
  chat runs; `core/testing/fakes.rs` fakes the runtime and Open WebUI.
- **conformance**: one test walks `REGISTRY` and, for every action and
  every surface it is offered on, checks: another owner's actor is
  refused or sees nothing (the other owner's reads run before his
  changes, which carry the first owner's words); a change with an audit log that refuses
  writes changes nothing; no argument's value is in the audit log;
  every table has row-level security forced and the gateway holds
  exactly the rights declared; no action declares an argument naming
  who it is for or what was decided; every word is `Words`, none empty,
  printed for review; every card draws safely with hostile text in
  every outside place (with the cards, T013); every action's schema is
  in the subset and its sample arguments fit its type. **Real ids**: a
  feature with an action that takes an id (`id`, `…_id`) declares a
  `Seed` (test builds only, `Feature::seed`): it writes one owner's data
  through a `Cx` of the core's, its text holding the walk's mark, and
  names an id for each such argument. The walk seeds ana and ben, makes
  every such call on every surface with the other's ids (reads first),
  and fails if either's rows change or a read shows the other's data;
  then each call with its owner's own fresh ids must be found on some
  surface. Such an action without a seed fails the walk. The walk is
  `core/testing/conformance.rs`, and features built to break the rules
  must fail it.
- **feature**: a feature's own rules, with its outside service faked
  at its seam, in `features/<id>/tests.rs` on the same world
  (`w.card`, `w.draw`, `w.press` drive a card as the person;
  `testing::fakes::FakeService` is a service on loopback that answers
  each request (method, path, query, basic login, body) from a closure,
  which may keep state, and keeps each request, put at the component's
  address through `Settings::outside`). Memory's is the first; `web`, `wiki`,
  `weather` and `places` are the first with an outside service.
- **stack**, **eval**: as the ledger assigns.

`make check` runs the first three tiers. The ledger
(`../ledger.md`) names the tier for every guarantee.

## 14. The agent's surface, the relay and the ports

- **The MCP tools** (`core/agents/mcp.rs`) on the agent port, behind
  the agent's token (`agents/auth.rs`: by hash through the directory,
  401, 429 past 20 failures a minute from one source, a valid token
  always served, a window's first failure audited alone and the rest as
  one count). The tools are one per action of granted, registered
  features that is offered as a tool in the run's kind
  (`agents::offered`: a `ChatRun` change only in a chat's run), named
  `<feature>_<action>`; a call is one `Kernel::act` in the agent's run
  in progress, and its reply is the result under the untrusted header
  with `told` and `notices` (specs/038, ADR 0044, which removed
  `search` and `describe`). An agent granted scripts (on unless the
  agents file says `scripts = false`, ADR 0097) is also listed `execute`; from another it is
  refused and audited. `execute` runs in the agent's run in progress
  (none: nothing runs); its execution gets a capability (`agents/caps.rs`: 43
  characters, bound to the agent, the execution and the run, at most
  `max_calls` calls, revoked at the end). The executor's deadline is
  the script's plus the kernel's hold. The reply is the script's outcome
  under the untrusted header, with `told` (the core's words about the
  calls' effects) and `notices`. A client that takes URL elicitation is
  pointed at each new ask's status page (`/status/<ask>` on the
  people's port: who waits for whom for which action, nothing else; GET
  only, no frame); its answer decides nothing. A cancelled request stops
  at once.
- **The gate** (`core/agents/observe.rs`; specs/093 FR-001 to FR-009,
  FR-033; ADR 0089 d1, d2): every result an agent receives is read in
  code at the surface that builds it (an action's tool, `execute`, the
  executor's `/call`), in every kind of run. A sitting is one run. A
  call takes its place in the sitting before it is made
  (`observe::reserve`, with the run's row locked, so calls made at once
  are counted one after another and a restart loses no count); with
  none left of `Settings::calls` (ten; `[sitting] calls`, 4 to 40), or
  once one call has brought back one result three times, calls are
  closed: the call is answered with the closed line, kept as `closed`
  and not made. A call that came back gets exactly one label, the
  first that fits of `failed` (refused or errored), `asked`, `empty`
  (a read whose result holds nothing: null, an empty text, an empty
  list, or an object whose lists are all empty and that has no text of
  its own; or the feature's own rule, `Feature::empties`), `repeat`
  (the same tool and arguments brought back the same result earlier in
  the sitting), `cut` (longer than its room, or the result says so:
  `cut`, `more` or `truncated` is `true`) and `none`. The gateway's
  lines stand first in the result, before the untrusted header, in
  this order: the label's line, the hand-over line (on the call
  numbered `Settings::hand_over`, six, in a chat's or a schedule's run;
  never on a `cut` result), "Two calls are left this sitting." and the
  closed line. Each is fixed words; the only slot is the name of the
  tool that takes long work (`Feature::takes`), from the registry, for
  an agent granted that feature in a run that may hand over. That tool
  is never counted, works once calls are closed, and gets no label:
  its answers are the gateway's own words. A script is not a call of
  its own, but none starts once calls are closed; each call it makes
  takes its place, `/call` answers with the lines in `gate` beside `ok`
  (429 for a call not made), and `execute`'s reply is labelled from how
  the script ended and carries the lines its calls brought about the
  sitting. The gate changes nothing about outside text. The runtime
  keeps only a fixed ceiling of its own on a turn's steps, above any
  budget, and is told nothing of the count.
- **The executor's `/call`** (`agents/call.rs`), bound only when an
  agent is granted scripts: the capability, only
  from an address the agent's executor's host resolves to, then
  `Kernel::act` as `Kernel::agent_in(agent, run)`. A missing, forged,
  expired, revoked or used-up capability, an agent's token, or another
  peer is refused and audited (no address, no capability). The script
  gets `{ok, result}` and the gate's lines for the call (`gate`). The executor's wire format uses the
  vocabulary's words: a call is `{feature, action, args}`, and a script
  is sent with the agent's `features` (`sesh_core::OfferedFeature`,
  each with its `actions`).
- **The chat relay** (`core/relay/`): §6's chat run, the owner check
  (Open WebUI's HS256 user header and the owner's linked account),
  what reaches the runtime and the person (the plain reply; the run's
  deliveries as cards, every `embeds` event carrying all of the reply's
  cards so far; no text of the gateway's), and what was dropped audited
  by kind and count. A refused chat is one audit row and reaches
  nothing.
- **The seams**: `seams/executor.rs` (send a script, read its result
  under a limit), `seams/runtime.rs` (forward a chat; a background run
  with the runtime's own key, its reply read under a limit and reduced
  like a chat's), `seams/webui.rs` (`Chats`), `seams/ntfy.rs`,
  `seams/keys.rs` (each runtime's key and each person's chat key, by
  name from the environment).
- **The boot** (`main.rs`): the settings file (`SESH_GATEWAY_CONFIG`,
  `GatewaySettings`, whose `[features.<id>]` and `[outside]` are
  checked by `declare::check_settings` and `declare::check_addresses`;
  `sesh.toml`'s `[gateway.features.<id>]` and `[gateway.outside]` pass
  through to them), the agents and users files
  (`directory::Files`, read again when they change), the gateway
  database (`SESH_AUDIT_DATABASE_URL`, Postgres only: the actions' pool
  and the audit log's own), and the seams from the environment; then
  `Kernel::new(.., features::REGISTRY, ..)` and `ports::serve`. The
  binary's `schema` prints §5's JSON before reading any configuration.
- **The ports** (`core/ports.rs`): `serve(Gateway, Listeners, Periods)`
  serves the agent port (MCP, `/health`), the executor port (`/call`),
  the people's port (the card routes, the theme, the icon font,
  `/status/<ask>`, `/health`; no `/admin` route; an agent's token is
  refused and audited on every route), the chat port (the relay) and
  the admin port (`commands::router`), and starts every job under one
  supervisor (`start_core_jobs`, the failed-login windows, the quiet
  hours' release). `ports::plan` says where each binds
  (`sesh_core::layout`): loopback and the default route's address, a
  configured list winning, and each network's exact alias address; an
  alias without one stops the gateway. The egress port (`:7004`, §7a)
  listens on the gateway's alias on each agent's session-container
  network only.

## A job's list (specs/100, ADR 0098)

A change declared `InJob::Listed`, called in a job's `do` step that
names its tool where it would ask, is appended to the run's list
(`core/lists.rs`, table `list_rows`): checked, audited as asked, never
run, and answered with the gateway's fixed line and the count. A
standing rule's refusal still refuses; its allowance still makes the
change. When the run ends the scheduler closes the list into one ask
(identity `list:<id>`), each row with what its change was about then
(`Listing::before`); the run ends waiting on it. Its card is the core's
(`core/cards/list.rs`): every row ticked but one whose "before"
couldn't be read, no standing rule. On the person's yes the kernel
makes each ticked row as the agent that listed it, through the
change's checks and the audit, skipping a row whose "before" changed;
the list's entry in the run's record is settled `done` when one was
made. A made row counts for the job's guard against a change made
twice. Rows are deleted 30 days after their list ends.

In a job's run a script may make `gateway.job_max_calls` calls (500)
within `gateway.job_deadline_secs` (180 s); elsewhere `max_calls` (50)
within `deadline_secs` (30 s).
