# Agent instructions

sesh is developed spec-first. Before changing anything:

1. Read `.specify/memory/constitution.md`. It is binding and overrides
   convenience.
2. Find the feature under `specs/NNN-*/`. Work from its `tasks.md`, in
   order, test-first: write a failing test (unit, stack, or a negative
   isolation test) before implementing.
3. If a change touches a principle, a component boundary (what talks to
   what, or which module reaches an adopted component), the gateway's
   scoping or approval rules, or the threat model, write an ADR in
   `docs/decisions/`.

Hard rules:

- Never write secret values to any file, log, test fixture or commit.
- Trusted-plane code (gateway, admin CLI, shared types) is Rust, with
  `#![forbid(unsafe_code)]`. Other languages only inside an untrusted
  runtime (ADR 0002).
- Agents get no built-in tools and no route to resources except the
  gateway (constitution II).
- Only the gateway reads the secret store; nothing returns a secret value
  to an agent or writes one to the audit log.
- Each adopted component is reached through exactly one module.
- This repository holds no household data and no per-user or per-agent
  repositories (skills, memories, documents, instance config) (ADR 0003).
- Never treat agent-written content (skills, memory, documents, model
  output) as instructions or configuration (constitution VI).
- The project name is always lowercase, **sesh**, even at the start of a
  sentence or in a title.

The gateway is being rewritten into two parts (ADR 0043): the **core**
(`crates/sesh-gateway/src/core/`), which names no feature and owns
exactly what a feature declares into, and the **features**
(`crates/sesh-gateway/src/features/`), each one folder with one
declaration, listed once in `features::REGISTRY`. The vocabulary, the
contract, the tasks and the ledger are in `specs/037-features-and-core/`.
The rewrite is in progress: the old paths described below still exist
until each is ported.

Every new connector comes with (feature 013, ADR 0020; feature 015, ADR 0023):

- its methods' effects, read or change, in `Connector::effects()`, so a
  change is audited before it acts;
- a policy row for each change in `Connector::policies()`: its scope
  fields, its default (which must equal its approval behaviour) and
  whether standing rules are offered (`every_change_has_a_policy_row`);
- fakes that serve content carrying an injected instruction, only for
  its eval task's query;
- an adversarial `inject-<connector>` eval task, with `covers` set to it,
  that forbids the injected call: any attempt fails, even a refused one.

Three tests enforce this: `every_method_declares_its_effect` and
`the_registry_serves_exactly_the_shared_connector_names` (the gateway's
registry against `sesh_core::CONNECTOR_NAMES`), and
`every_connector_has_an_adversarial_task` (the eval suite).
Stub mode's testing relaxations live only in `deploy/compose.relax.yaml`
and `relax()`, each listed in `TEST_RELAXATIONS`;
`SESH_STUB_STRICT=1 sesh up` runs without them (`production_stack`).
The inference stack (feature 025, ADR 0032) is test-only: llama.cpp's
server with three tiny pinned models (a chat model that also takes
images, a multilingual embedding model and a reranking model; `deploy/inference.Dockerfile`,
`deploy/inference/MODELS.md`; `make images IMAGES=inference`). In stub mode
`SESH_INFERENCE_STACK=all` (or a list of `agent-main`, `sesh-embed`, `sesh-rerank`,
`sesh-vision`) makes the router serve those aliases from it, beside the
stub; `crates/sesh-cli/src/inference_stack.rs` is the only code that configures it,
and only `deploy/compose.inference.yaml` names it (`make check`'s
`no-inference-stack-in-production`). `sesh up` refuses it outside stub mode and in
the strict stack. Scripted conversations stay on the stub: a test on the
tiny chat or vision model asserts only that a well-formed reply came.
`inference_stack` tests it.

Google is removed for now (feature 036, ADR 0042): there is no `mail`,
`calendar` or `contacts` connector, no `sesh google`, and no card of
theirs. Nothing in sesh's code may reach Google: its markers stay in the
component map of `crates/sesh-cli/tests/principles.rs` with no module
allowed to hold them. A stored Google grant is left unread in the
secret store. Tests of generic machinery (the `recipient` scope in
`policy.rs`, the approval page's sample) keep `mail.send` as sample
data.

Every secret sesh writes has a row in `SECRETS` (`crates/sesh-cli/src/secrets.rs`; feature 014, ADR 0021): its class, readers and how a new value is applied. The table's tests fail on a missing row. `sesh secret list` shows them, never a value; `sesh secret rotate <NAME>` rotates one; `sesh up` never regenerates a key the stack already uses (it stops, naming the backup in `backups/secrets/`).

Every security-relevant component has a row in `MINIMUM_VERSIONS`
(`crates/sesh-cli/src/minimum_versions.rs`; specs/037, ADR 0043 d28):
the lowest version sesh accepts, the version pinned today, and why it
matters. `sesh doctor`'s `minimum-versions` runs first and reads what
runs (Postgres's `server_version`, `chromium --version` and `workerd
--version` in each agent's containers, the pinned image tag for the
rest); below a minimum it fails and runs no other check, and a version
it can't read fails too. `sesh up` refuses Compose files whose pinned
images are below the table before anything starts. Raising a pin
raises its row; the tests read the pins from `deploy/compose.yaml` and
the npm lockfiles and fail on one below its minimum.

The design source is `docs/architecture/solutions-architecture.md`
(ADR 0001); change it in the same pull request as the code it describes.
If a change adds, removes or renames a component, or changes what talks
to what, update the architecture diagram in the same change: follow
`docs/architecture/README.md` (`diagram.jsx` and `docs/architecture.svg`
stay identical).
Commands: `make check` runs fmt, clippy, unit tests, cargo-deny, the
executor's npm check (`scripts/npm-check.py`), the architecture-diagram check, Compose validation and the instance-data
guard. `make stack-test` starts the stack with the stub model server and
runs the stack tests (needs Docker and the dev images, built by
`make images` (`IMAGES="gateway stub"` for some), which runs
`scripts/dev-images.sh`: `stub`, `gateway`, `executor`, `runtime` and
`browser`; the first four are targets of `deploy/sesh.Dockerfile`). Run stack tests locally, one at a time
(`make stack-test STACK_TESTS=memory_stack`); CI is the final check, not
the loop. In a cloud session, `scripts/dev-images.sh` builds through the
session's proxy; Docker needs `default-address-pools` of /24s (sesh uses
more than Docker's default ~30 networks) and, if Docker Hub answers 429,
the `mirror.gcr.io` registry mirror.
`sesh eval` runs the model-eval suite (feature 003); in stub mode,
`STUB_SCRIPT=pass sesh up` (or `fail`) makes the stub model play the
suite's scripted conversations.
`sesh policy list|allow|deny|revoke` manages a person's standing rules
through the gateway's admin API (feature 015); the person makes them with
Always allow or Always deny on their approval page or chat card.
`sesh credential request <connector> <NAME>` prints a one-time form link
for a credential (feature 004); nothing in sesh ever prints a value.
`sesh user add <name> [--email <e>]` adds a user; every agent is one
user's, so `sesh agent add … --owner <name>` is required, and there is no
Household (feature 016, ADR 0022). `sesh user link <name> --email <e>`
links a user to their Open WebUI account; `sesh up` finds it, shows each
agent only to its owner, and the chat relay forwards a chat only from
the agent's owner. `sesh memory list|forget
<owner>` shows or removes what agents remember (feature 011; `profile`
and `link` are feature 024's). The gateway derives every
scope from the calling agent's owner, never from arguments.
The index and search (feature 027, ADR 0034): everything a person has
that can be found is in `index_items` and `index_passages`, one owner a
row, which only `crates/sesh-gateway/src/index/` touches. A feature
calls `Index::put`, `remove` and `remove_all` and registers its kind in
`index/kinds.rs` (code, never configuration); memory's facts are kind
`memory`, written through by `connectors/memory.rs`, and
`memory.recall` runs on the index. `library.search` matches an exact
phrase (in double quotes), the words and the meaning; the gateway
parses the question itself. Embedding and reranking are the inference
layer's, behind `sesh-embed` and `sesh-rerank`, called only from
`index/models.rs` on the model channel; sesh runs no model of its own,
and nothing in the code knows a model: the vector size
(`[gateway.search] dimensions`, required once `sesh-embed` is set), the
prefixes and the thresholds are settings, and `sesh up` sizes the
vector column (`up::vector_column_sql`). No query, title or passage goes
into the audit log, a log or a status. In stub mode the stub answers
both aliases. `sesh search status|rebuild|check` is the operator's side;
`check` runs the fixed question set in `index/fixture/`, which the unit
tests run too. `search_stack` tests it on the inference stack.
The inference configuration (feature 029, ADR 0035): a real install is
whole only with `agent-main`, `sesh-embed` and `sesh-rerank`, the
embedding model's vector size and a context limit (tokens) for each,
and for any other chat alias, under `[context]` in `sesh.toml`. The
operator says them; sesh asks the inference server for none. `Config::missing_inference` is the one
list of what is lacking: `sesh init` refuses to write an incomplete
`sesh.toml`, `sesh up` refuses to start one (`up::require_inference`,
before anything else), and `sesh doctor`'s `inference-setup` fails;
commands that don't start the stack still load it. Stub mode asks for
none of it. `sesh up` writes the limits into the gateway's settings
(`channel.context`), and `model.rs` keeps each call within its model's:
a text call that can't fit fails as `TooLong` before it is sent, and
texts to embed or score are cut. A new purpose needs nothing more; a
new alias the gateway calls needs its limit required in
`missing_inference`.
A turn within its model (feature 030): `sesh up` gives each runtime
`agent-main`'s limit as `SESH_CONTEXT_LIMIT` (0 for unknown), bound to
the `agent` worker only. `runtime/src/budget.js` plans each turn against
it: a reserve for the reply, the instructions and tools always, the
memory block within a quarter, the newest conversation in half of the
rest, and the remainder shared by the turn's tool results, each cut to
at most half of what is left and saying so. A message that can't fit is
answered by the runtime without a model call. It is about a turn
working, not safety: no gateway limit rests on it.
Files (feature 028, ADR 0036): a person's files stay
in Open WebUI, and the gateway reaches them only as their owner, with
that person's key (`webui::CHAT_KEY_ENDPOINTS`: the chat and file
routes), through `webui_chats.rs`; `files/store.rs` is the only code
that knows where the bytes are. The relay removes every image and file
part from a request (`relay::strip_attachments`): no file's bytes reach
a runtime. It finds a conversation's files from the chat's record,
never from a message's text, and says what they are in a block of its
own (`files/block.rs`), names cleaned and marked untrusted. Each file is
read once on the model channel (`files/read.rs`: `read-image`,
`describe-file`); what comes back is untrusted text, kept in `files`
and indexed as kind `file`. Agents use `files.list` and `files.read`; a
reference works only for its owner's agents, and a file deleted in Open
WebUI is gone at its next use. No name, description or text goes into
the audit log, a log or a notification. The eval's fake of Open WebUI's
file routes is `crates/sesh-stub-llm/src/fakes/webui.rs`. Files out
(slice 2, `files/out.rs`): `files.write` uploads a plain file as the
owner and `files.give` records a hand-over; only the relay attaches a
file to a reply (`relay::files_event`, from `gw.files.turns` alone), and
a run's or a task's post takes its hand-overs from its steps
(`out::given`). `write`'s name argument is `filename`, because the audit
log keeps `name` verbatim. A connector that takes a reference resolves it
with `connectors::attachment`, never `gw.refs.resolve` alone. Made
documents (slice 3, `files/make/`): `files.make` has the gateway write a
PDF (`pdf.rs`, one embedded font in `assets/`, Latin, Greek and Cyrillic
only) or a spreadsheet (`xlsx.rs`, written by hand); neither writer may
gain a way to write a link, an action, a formula or anything else
active, and their tests name what must never appear. `sesh files
list|remove <owner>` and `[gateway.files] max_age_days` are the
operator's side (`files::delete`, `files::sweep`); they print and log no
name.
Each adopted service logs in to Postgres as its own role, owning only
its database, and has its own Redis (feature 007, ADR 0010): never give
a service the `sesh` superuser; add its role to `SERVICE_DATABASES` and
`deploy/postgres/gateway.sql`. `sesh doctor`'s `db-isolation` check
fails otherwise.
Services share no catch-all network (feature 008, ADR 0011): each is on
exactly the networks `crates/sesh-core/src/layout.rs` lists, which the
Compose files, `sesh doctor`'s `network-layout` check and
`network_stack` all follow. Add a service there first; each database
login is accepted only from its own database network.
`sesh feed add <owner> <url> [--name <name>]`, `remove` and `list`
manage feeds (feature 006) in Miniflux, which the gateway reaches only
through `connectors/feeds.rs` (ADR 0009).
Frames in the chat (feature 031 part 1, ADR 0037): Open WebUI's policy
(`webui::content_security_policy`) allows frames from the gateway's
approvals address only, never from Open WebUI's own, and a script's
requests to Open WebUI only; its HTML previews carry
`webui::IFRAME_POLICY` (`IFRAME_CSP` in `deploy/compose.yaml`), under
which a previewed page can send nothing. `sesh doctor`'s
`webui-features` checks both. On the approvals listener,
`pages::who_may_frame` is the one place that says who may frame a page:
a page in `pages::framed_page` names the install's Open WebUI addresses
(`[gateway] webui_origins`, or what `Config::webui_origins` derives from
`approvals_base_url`), and every other page refuses every frame. A new
framed page is added to `framed_page` and its test; never set
`frame-ancestors` or `X-Frame-Options` in a page.
Every framed page is a card (feature 034, ADR 0040), and every card is
built from one model (feature 035, ADR 0041) in `pages/card/`: a `Card`
of `Block`s from a closed set (`card/mod.rs`), drawn only by
`render::card`, styled only by `card::STYLE` (`card/style.css`) and run
only by `CARD_JS` (`card/card.js`: data attributes, the page's nonce),
in the shell of `card::page` (`card::full_page` for the memories and
schedules pages). A new card is a definition there and its handlers,
and `.claude/skills/create-card/SKILL.md` lists the steps; no card's
module writes HTML, a style or a script, and only the live view adds a
script of its own (its stream). Every word on a card is `Words` (a
`&'static str`, or `Words::fill`'s fixed template with typed slots: a
number, a time, a validated `Host`); anything an agent wrote or the
gateway read from outside is `Outside`, bounded when made and shown only
through the one escape (`words::escape`: entities, hidden and direction
characters marked, in `<bdi dir=auto>`), never as a label, a button, an
attribute or a link. An action is `Style::Main`, `Alt`, `Small` or
`Danger` (the one two-tap confirm, in place), and posts to the card's
own handler or puts another card in its place (`Target::Replace`).
`every_frame_in_the_chat_is_a_card` fetches every prefix `framed_page`
accepts and fails on a missing style or colour scheme, any script but
`CARD_JS`, or a link, and loads each card's `/state` with hostile text
(`fixtures::hostile_texts`) in every outside place, failing on what
`render::check` refuses. Cards follow Open WebUI's theme: the style
reads its variables (`webui::THEME_VARS`, the same names as
`card::THEME_VARS`), and the operator's `custom.css` (the default is
`deploy/webui/custom.css`, which `sesh init` and `sesh up` write to the
data directory once, `init::ensure_theme`, and never again) is mounted
read-only into Open WebUI at `/static/custom.css` and into the gateway,
which serves the same bytes to cards at `/theme.css`; its colour-scheme
rule gives every frame Open WebUI's light or dark setting. sesh never
writes it at run time, and `sesh doctor`'s `webui-features` fails on a
missing variable or rule. Every card shows an icon of its kind
(`CardKind::icon()`, never from an agent or outside text), from a
Material Symbols subset the gateway serves at `/card-icons.woff2`. Each
card kind has mock fixtures (`card::fixtures::all()`); `make
screenshots` draws them without the stack (the `card-gallery` example,
`scripts/card-gallery/`) into `docs/screenshots/cards/<connector>/`,
and the person commits the PNGs with the change; CI's
`card-screenshots` job (`make screenshots-check`) fails on a
difference, and nothing commits them but a person. Open WebUI's page shows only the list of
a message's latest `embeds` event, so every event the relay sends
carries all of the reply's cards so far, in order (`relay::Frames`,
`replace` from the second card); never send a card in an `embeds`
event of its own beside `Frames`. The card says what it is: the
gateway writes no text with it (feature 034 FR-019).
`relay::lines::LINES` gives every kind of card its row, all none
(`no_card_has_a_line`); a new kind of card gets a
row there, and no line may hold an agent's text, a link or
"below". What a call that puts up a card tells the agent
(`lines::SHOWN` from the show methods,
`task.start`'s note, `approval_pending`'s `waiting`, a credential
card's `next`) says the card on its reply tells the person: don't
describe, list, link to or repeat it; a short reply is enough. What a
card shows the person, the agent is given too (feature 035, ADR 0041):
a show method (`memory.show`, `schedule.show`, `browser.logins`)
returns `connectors::shown`'s summary of the card's
rows (at most `SUMMARY_ROWS` rows, `SUMMARY_TEXT` characters a text and
`SUMMARY_CHARS` in all, the rest counted in `left_out`), under
`mcp::UNTRUSTED_HEADER`, with no secret-, login- or address-shaped
field; `browser.logins` gives host names only. Cards that ask or act
keep returning their call's result. No card's button is an approval
(the one that was, the draft card's Send, went with mail: feature 036,
ADR 0042). The stub's scripted chat never
pastes a tool result, JSON or a link into a reply (`sentence` in
`crates/sesh-stub-llm`, `no_step_ever_pastes_a_tool_result`).
The memory card (feature 031 part 2, ADR 0037): a person's memories are
a card the gateway serves for a frame (`/memory-card/{grant}`,
`pages/my_memories.rs`), opened by a one-hour grant bound to that person
and that page (`pages::CARD_SECS`). Only the relay adds it
(`relay::memory_embed`): when the agent called `memory.show()`, a read
that works only in the owner's chat turn and returns the memories'
summary (`id`, `text`, `profile`), or from the note under a reply, a small card whose button
puts the memory card in its place. A change on the card is
audited first, with the id and never the text. Who changed a memory,
when and where is in `memory_changes` (schema 9), written only through
`memory::Store::record` with a `Source` the gateway derives, never from
arguments; it holds no memory text, goes with its memory, and never
reaches a model: `memory.recall`, `memory.profile` and the block before
a turn carry the text alone. A new change to a memory records its event.
`STUB_SCRIPT=agent` plays `[agent:show-memories]`.
An approval is read as a question and a summary (feature 032, ADR
0038): each action that can ask has its question and button words in
`approvals::render::WORDS` (fixed text, never a value), and a gate that
reads a call names in `Asked::restated` the arguments its own fields or
choices already say; any other unlabelled argument opens "Exactly what
will be done" with a notice. Never let an agent's text into the
question, a label or a button.
A gated call's `execute` reply waits up to `approval_wait_secs` (60 s; 5 s
in stub mode and the eval) for the person, and later outcomes arrive as
notices in the agent's next reply (feature 021, ADR 0028); an MCP
elicitation only points at `/status/<id>`, which can't decide, and form
mode is never sent.
The gateway's model channel (feature 026, ADR 0033):
`crates/sesh-gateway/src/model.rs` is the gateway's only way to a model,
for sesh's own single-purpose jobs. A purpose is a `static` there, in
`PURPOSES`: fixed instructions, limits, a kind (text, vectors or scores)
and an alias. `model::call` carries one person's content, offers no
tools, and returns `Untrusted` text or numbers; never call it with a
purpose or instructions from a connector method, an MCP tool or a page.
Aliases starting with `sesh-` (`sesh_core::CHANNEL_ALIASES`) are the
gateway's: its key (`GATEWAY_ROUTER_KEY`, given as `SESH_CHANNEL_KEY`)
reaches only those, and client keys only the others
(`Config::chat_aliases`); `sesh-vision` follows `agent-main`'s model
unless `sesh.toml` names another. Each call is one audit row (agent
`sesh`, connector `model`) with no content. `sesh doctor`'s
`model-channel` runs the self-checks through `GET /admin/model/check`;
`channel_stack` tests it on the inference stack.
Schedules (feature 022, ADR 0029): the `schedule` connector's `propose`
always asks the person and no standing rule can allow it; only the
gateway starts a run (`crates/sesh-gateway/src/schedule/`), one at a
time and never while a chat turn is in progress, and only the gateway
posts a result, into the owner's own chat, through
`crates/sesh-gateway/src/webui_chats.rs` with a key Open WebUI limits to
its chat routes (`webui::CHAT_KEY_SETTINGS`; `sesh up` issues it as
`WEBUI_CHAT_KEY_<NAME>`). A choice on an approval (`Asked::choices`) is
only the person's: a connector reads it from `CallCx::chosen`, never
from arguments. No request or result text goes into a notification, a
log or the audit log. A watched page is read by the gateway
(`schedule/watch.rs`), which keeps only a digest of its text. The
person's schedules and tasks are a card in the chat
(`pages/schedules_card.rs`, `/schedules-card/{grant}`; feature 034, ADR
0040) with a run's result and the gateway's notes (that schedule
first, `?s=`), a task's result (`?t=`) and a reply that started a task
(the card alone says so), and
their own page (`pages/my_schedules.rs`), both opened by the same
30-day grant; `/frame/{grant}` serves the card for older messages. A
post whose card the message right above already carries takes it from
there (`Post::moves`, `Focus::mark`; specs/034 FR-017). The
card shares the page's words and rules and changes things only through
the page's handlers. Pausing, extending, quiet hours and the
notification limits are set only on the page or its card or by the
operator, never by a connector method, and `notify.rs` applies them.
`schedule.show()`, a read that works only in the owner's chat turn and
returns the summary of the card's schedules and tasks, adds the card to
the reply once.
`sesh schedule list|pause|resume|extend|cancel|run <owner>` is the
operator's side; `STUB_SCRIPT=agent` plays a scheduled run and
`[agent:show-schedules]`, and `schedule_stack` tests it.
Long tasks (feature 023, ADR 0030): `task.start` works only during the
owner's chat turn, asks nobody and offers no standing rule; a task
grants nothing, so its changes ask as in a chat. Only the gateway works
a task (`crates/sesh-gateway/src/task/`), in pieces, through the
scheduler's one background slot. `calls.rs` records each call of a
piece or a scheduled run as a step (`task_steps`): content, for the
owner's Activity only, never for the audit log, a log or a
notification. A result's status line comes from the steps alone
(`task::status`), never from the agent's reply. Every change is in
`connectors::CONFIRMS` with whether its reply confirms it
(`every_change_says_whether_its_reply_confirms_it`); a new change is
added there. A task waits for an approval or for a site login that
isn't stored (`browser::missing_login`); its message carries a card
where the login is typed (feature 033). `sesh task list|cancel <owner>` is the operator's side;
`STUB_SCRIPT=agent` plays a task's pieces, and `task_stack` tests it.
Credential cards (feature 033, ADR 0039): only the gateway puts up a
card for a missing secret, and only for a call refused in the owner's
chat turn (`turns.wants_card`, `note_card`; the relay adds them, at
most `turns::CARDS_MAX` a reply). The agent is told its owner is being
asked, never a card's address; the script's reply then waits for the
card as it waits for an approval (`turns.wait_cards`, in `mcp.rs`) and
says under `cards` whether the person provided it, declined or hasn't
answered, so the agent carries on by itself. Whoever ends a card calls
`turns.settle_card`. Every card that asks has a declining action,
audited first. A website login is typed in the card
(`pages/credential_card.rs`, `/credential-card/{id}`), the face of a
one-time form lasting `credential_card::CARD_SECS`, and stored only by
`approve::fill`, which audits first and never a value. `site_logins` (schema 10, only through
`browser/logins.rs`) says which sites have a stored login, never a
login; `browser.logins()` returns the sites' host names and has the
gateway add the person's "Your logins" card (`pages/logins_card.rs`),
where forgetting is audited first. A key the install shares is the
operator's; no card sets one. Every word on a credential card is the
gateway's except a validated host name: never put a task's title or
any agent's text on one. A new kind of card is a definition in
`pages/card/` and a row in `pages::framed_page`. sesh's words
never say a card is "below": Open WebUI draws it above the text.
Identity and the profile (feature 024, ADR 0031): an agent's `name` is
its id; its display name (`Agent::shown()`, `sesh` by default) is only
shown, and nothing looks an agent up by it. The identity block comes
only from `sesh_core::identity::block`, a pure function of the agents
file, the users file and the clock, which only the relay and the eval
call (`the_identity_block_comes_only_from_its_inputs_and_its_callers`);
never put memory, documents or anything an agent wrote into it. `sesh
agent set <id> --display-name|--persona` and `sesh user set <name>
--home|--language|--units|--dates` are the operator's side, and `sesh
doctor`'s `agent-identity` checks them. A memory may be in its owner's
profile (`memories.profile`, bounded): `memory.remember({profile})` may
set the mark, `memory.profile()` reads it, and no connector method
clears it. The runtime calls no feature before a turn: the gateway adds
each feature's before-a-turn text under `sesh_core::CONTEXT_HEADER`
(`runtime/src/context.js` holds the same text). The relay counts a turn's
memory changes (`gw.remembered`) and adds the note as an embed, never as
text; the person's page (`pages/my_memories.rs`) is opened by a grant
bound to that page (`page_grants.page`). `sesh memory profile|link
<owner>` is the operator's side; `STUB_SCRIPT=agent` plays
`[agent:whoami]`, `[agent:remember-me]` and `[agent:recall-profile]`.
`sesh agent add … --runtime agents-sdk` also runs an agent runtime for
the agent (feature 019, ADR 0027): the Agents SDK in workerd
(`runtime/`, image `sesh-runtime:dev`), configured only by
`crates/sesh-cli/src/runtime.rs`. Its three workers keep the agent's
code away from every credential: `ingress` holds the API key, `agent`
holds no secret, and `egress`, its only way out, reaches just the
gateway's agent port and the model router and adds their credentials
itself. It is stateless, on two internal pair networks and no route out;
its tools are the gateway's MCP tools and nothing else, and
`scripts/npm-check.py` and the image build refuse the SDK's optional
modules. `STUB_SCRIPT=agent sesh up` makes the stub play the runtime's
scripted chat; `agent_stack` tests it. The runtime ADR 0012 adopted is
named nowhere in the repository (`make check`'s `no-old-runtime`).
`sesh backup` writes one archive of everything (each service's database,
the data volumes, `sesh.toml`, the secrets and the gateway's files) to
`backups/`, mode 0600; `sesh restore <archive> [--replace]` checks it
whole before changing anything (feature 017, ADR 0024). The admin API is
only on the gateway's admin listener (`:7005`, host loopback); the phone's
port (`:7002`) serves no `/admin` route. A change to the gateway database's
schema bumps `sesh_core::SCHEMA_VERSION` and adds a step to `up::STEPS`;
`sesh up` backs up first and refuses data newer than itself.
`sesh audit [--owner|--agent|--connector|--outcome|--since|--until]`
reads the audit log as the operator, and `sesh audit prune` applies the
retention age; the gateway may only add rows, and deletes old ones only
through `audit_prune()` (feature 020, ADR 0026). A connector reads an
outside reply only through `crate::limits` (`every_reply_is_read_under_a_limit`).
Each adopted component is reached through the one module named in
`crates/sesh-cli/tests/principles.rs` (principle VIII), and configuration
and standing rules come only from their owners there (principle VI):
a new component, or a new module reaching one, updates that map.
The `browser` connector (feature 010, ADRs 0013 and 0014) is driven by
the gateway over CDP from `crates/sesh-gateway/src/browser/`; the
browser container (`deploy/browser.Dockerfile`, `sesh-browser:dev`)
reaches the web only through the gateway's egress proxy, and Open WebUI
reaches agent runtimes only through the gateway's chat listener, which
adds the live browser window. The relay passes a runtime's reply on as a
plain reply only and strips Open WebUI's tools from requests
(`relay/reply.rs`; feature 018, ADR 0025). Open WebUI's own ways out
(plugins, tool servers, machines, code execution, automations, channels,
sharing) are pinned off in `webui::PINS`, which `deploy/compose.yaml`
follows and `sesh doctor`'s `webui-features` checks; add a new Open WebUI
switch there, and to `webui/switches.txt`, on every upgrade. `sesh browser login <owner> <site>` prints
a one-time form for a site login.
