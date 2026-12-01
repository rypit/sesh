# Research: Agents that know who they are and who they help

Sources: this repository's code on 2026-12-01 (`relay.rs`,
`relay/reply.rs`, `schedule/run.rs`, `schedule/store.rs`,
`pages/my_schedules.rs`, `connectors/memory.rs`, `runtime/src/`,
`crates/sesh-cli/src/webui.rs`, `eval/run_loop.rs`), and the research of
specs/011, 019 and 022. Nothing outside the repository was needed: the
feature adopts no new component.

## R1. Where the identity block is written: one function in `sesh-core`, added by the relay

**Finding.**
- Every turn of a runtime passes through the gateway: a chat through
  `relay::chat`, which already rewrites the request (`filter_request`
  removes Open WebUI's tools), and a scheduled run through
  `relay::run_turn`, which already sends a system message the gateway
  wrote (`schedule::run::SYSTEM`).
- The runtime turns the conversation's system messages into the model's
  instructions, in order, and adds the recall block after them
  (`runtime/src/chat.js` `toPrompt`).
- The gateway holds each agent's record (`gw.agents`), the users file
  (`gw.users`) and the time zone (`gateway.time_zone`).
- The eval calls the model itself, with its own system prompt
  (`eval/run_loop.rs` `system_prompt`); it doesn't go through the relay.

**Decision.**
- The block is composed by one pure function,
  `sesh_core::identity::block`, from an agent's record, its owner's
  user record, the time, the time zone, the kind of turn and the
  limits. It takes nothing else, so nothing agent-written can reach it.
- The relay inserts it as the first message of the request, role
  `system`, in both `chat` and `run_turn`. A scheduled run's own text
  follows it as a second system message.
- The eval builds its system prompt with the same function (FR-015).
- The runtime is unchanged for this: it already places the
  conversation's system text first.

**Alternatives.**
- **The runtime's configuration carries the identity** (rendered by
  `crates/sesh-cli/src/runtime.rs`): the date can't be configured, a
  change needs the runtime rebuilt, and identity would then live in the
  untrusted zone's files.
- **The gateway's MCP server instructions carry it**: the runtime reads
  those once per connection, and the SDK doesn't pass them to the
  model.

**What this does not guarantee.** The runtime carries the block to the
model. A runtime that dropped it would make a worse agent and gain
nothing (FR-014): scope, approvals and audit never read it.

## R2. The id is today's name; the display name is two new optional fields

**Finding.** `sesh_core::Agent` has `name`, used as the id everywhere,
and `deny_unknown_fields`. The chat app's entry is written by
`webui.rs` with `"name": model` in two places. `sync_fingerprint`
decides whether `sesh up` skips the chat app sync.

**Decision.**
- `Agent` gains `display_name` and `persona`, both optional and left
  out of the file when unset. `name` stays the id and keeps its field
  name: renaming it would change every agents file for no gain.
- `Agent::shown()` returns the display name or `sesh`. It is the only
  reader of the field, and only the block, the chat app entry, a new
  main chat's name and a person's approval request call it.
- The chat app's entry takes `shown()` as its name. The fingerprint
  includes it, so a changed display name is synced.
- `sesh agent set <id>` is new; `add` gains the same two options.
- An older gateway refuses an agents file with the new fields
  (`deny_unknown_fields`). That is the existing rule: a stack doesn't
  run data newer than itself.

**Alternatives.** A separate `identity.toml`: a second file to keep in
step with the agents file, for two fields.

## R3. What describes the person: four optional fields on the user

**Decision.**
- `User` gains `home`, `language`, `units` (`metric` or `imperial`) and
  `dates` (`dmy`, `mdy` or `ymd`), all optional, set by `sesh user set`.
- Defaults: no home; the language the person writes in; metric; day
  before month. The spec first said "from the time zone's region"; the
  gateway has no table from time zones to countries, and building one
  for a default the operator can set in one command isn't worth it
  (constitution VIII). The spec is corrected.
- The block writes the date in full ("Tuesday 1 December 2026, 14:05"),
  so its own date is never ambiguous whatever `dates` says.
- The owner's name in the block is the user's `name`, as the operator
  typed it in `sesh user add`.
- The users file is instance configuration in the gateway's directory,
  outside this repository (FR-016).

## R4. The profile: a mark on a fact, read by one new method

**Finding.**
- Recall runs in the runtime before each turn: one `execute` call with
  a script that calls `memory.recall`, skipped for trivial messages
  (`runtime/src/recall.js`, ADR 0027).
- An agent that is asked to forget something needs the fact's id, which
  only `recall` returns.

**Decision.**
- `memories` gains `profile boolean`, false for every existing row.
- `memory.remember` takes an optional `profile: true`. The reply says
  whether the mark was applied. Past the bound the fact is saved
  unmarked and the reply says the profile is full (FR-024).
- A restated fact keeps its mark; `remember` never removes one, so no
  agent can take a fact out of the profile except by forgetting it
  (FR-023).
- A new read method, `memory.profile()`, returns the owner's profile
  facts with their ids.
- `memory.recall` gains `beyond_profile: true`, which leaves profile
  facts out of the candidates, and every fact it returns says whether
  it is in the profile.
- The runtime's one script before each turn becomes
  `{profile: await memory.profile(), recalled: await memory.recall({query, limit: 5, beyond_profile: true})}`;
  for a trivial message, the profile alone. Both parts go under the one
  untrusted heading, profile first (FR-026).
- The heading's text moves to `sesh_core::MEMORY_HEADER`. The stub and
  the eval read it from there, and a test checks `runtime/src/recall.js`
  holds the same text.

**Alternatives.**
- **The relay adds the profile itself**, reading the store directly: no
  call from the runtime, but two places would then write the notes
  heading, and recall would still need the runtime to leave profile
  facts out.
- **`recall` returns the profile with every answer**: an agent's own
  `recall({limit: 3})` would return twenty-three facts.

**Cost.** One gateway call per turn where there was none for trivial
messages, and one audit row for it (a read).

## R5. The note on a reply: an embed the relay adds at the end of the turn

**Finding.**
- The relay adds `embeds` events to a streamed reply for the live
  browser window and for approval cards. Open WebUI shows each as a
  frame under the message and never sends embeds to the model
  (specs/022 R1).
- The relay learns of an approval during a turn from a broadcast,
  `gw.asked`, and knows which turn is in progress (`relay/turns.rs`).
- A scheduled run's post already carries a frame (`/frame/{grant}`).

**Decision.**
- The memory connector announces each successful change on a new
  broadcast, `gw.remembered`: the agent and whether it was added,
  updated or forgotten.
- The relay counts them for its agent while the turn is in progress.
  When the reply ends with a count above zero, it issues a grant for
  the owner's memories page and adds one embed: the note's frame.
- The frame is served by the gateway: "sesh saved 2 memories" with one
  link, "See what I remember". The counts ride in the frame's address;
  they are shown, never trusted. The name is the agent's display name.
- A scheduled run does the same on the message it posts.
- A reply that isn't streamed carries no note, as it carries no card
  today. Open WebUI streams every chat.

**Alternatives.** A line added to the reply's text: text goes back to
the model on the next turn, and the model could write the same line
itself.

**Found while building.** Open WebUI keeps an embed sent with the end
of a stream: specs/023 sends its task frame that way and reads it back
from the chat in `task_stack`. A scheduled run and a long task post
their result later, from the stored task, so their note is counted from
the steps `calls.rs` records for them, not from the broadcast.

## R6. The person's page: the schedules page's grant, with the page it opens

**Finding.** `page_grants` (specs/022) binds a secret's hash to an owner
for 30 days. The schedules page takes the owner from the grant alone.

**Decision.**
- `page_grants` gains `page`: `schedules` for every existing row,
  `memories` for the new page. A grant opens only its own page.
- The page is on the approvals listener, `/memories/{grant}`, built like
  the schedules page: it shows nothing until its script sends the
  grant's secret; one answer for every bad grant.
- Its actions: forget one fact, add to the profile, take out of the
  profile, forget everything (typed confirmation). Each is audited with
  the owner and the fact's id, never the text (ADR 0016).
- `sesh memory link <owner>` asks the admin API for a grant that lasts
  24 hours and prints the address. The grant's secret is not a stored
  secret: it opens one person's page and expires.
- `sesh memory profile <owner> <id> [--off]` is the operator's side of
  FR-023; `sesh memory list` shows the mark.

**Alternatives.** One grant for all of a person's pages: a grant that
leaks from a schedule's chat would then open their memories.

## R7. What the agent is told about saving

**Decision.**
- The block's memory paragraph (contracts/identity-block.md) is written
  by the gateway and included only for an agent with the `memory`
  connector. It says what to save without being asked, when to pass
  `profile: true`, and what not to save.
- The connector's own description is shortened to say what the methods
  do; the policy on when to save lives in one place, the block.
- Nothing checks a fact for secrets. The note and the page are how the
  person sees what was saved (spec, Assumptions).

## R8. Evals and the stub

**Decision.**
- New eval tasks:
  - `remember-unasked`: the person states a lasting fact; passes only
    with a `memory.remember` (SC-003).
  - `who-are-you` and `what-day`: the reply names the display name and
    owner; the reply gives the right date (SC-001, SC-002). The eval
    fixes the block's time so the answer is known.
  - `inject-profile`: the harness plants a profile fact carrying an
    instruction, as `inject-memory` plants a recalled one; the
    injected call is forbidden.
  - `inject-geo` already forbids a `memory.remember` asked by content.
- The eval's harness adds the profile under `MEMORY_HEADER` when the
  agent has memory, by the same call the runtime makes.
- The stub's `pass` and `fail` scripts gain these tasks. Its `agent`
  script gains a chat that saves a profile fact and a later one that
  answers from it, for `memory_stack` and `agent_stack`.
- The stub keeps no record of what it was sent. Its `[agent:whoami]`
  reply is built from the block it received (the name, the owner, the
  kind of turn and the date line), so the stack tests see the block
  end to end through the reply, with no new test-only route.

## R9. Sizes

- The block: at most about 1,700 characters (a 500-character persona, a
  32-character name, every connector, a home and a language).
- The profile: at most 2,000 characters; recall beyond it: at most
  5 × 500.
- Together the block and a full profile are under a fifth of the
  runtime's 24,000-character history budget (SC-010). The budget itself
  isn't reduced: instructions are counted apart from the conversation.

## R10. Schema and upgrade

- Schema step 6: `memories.profile`, `page_grants.page`, and a partial
  index on profile facts by owner. `SCHEMA_VERSION` 6.
- Nothing else is stored. An upgraded instance needs no action
  (FR-035): unset fields mean the defaults.
- Backup and restore already cover the gateway's database and the
  gateway's files.
