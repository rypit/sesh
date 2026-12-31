# Vocabulary: features and a core

One page (specs/037, ADR 0043). Each term has one example from today's
code, checked on 2026-12-04. `gw/` is `crates/sesh-gateway/src/`.
"Today" names where the thing is now, which is often not where this
spec puts it.

## The two parts

**Core.** Exactly the things a feature declares into: the kernel and
runs (with the scheduler and the chat relay), the card model, the
index, file references, hooks and deferred work; and the gateway's
ports and the shared seams. It names no feature. A thing only one
feature uses stays in that feature.
*Today*: `gw/calls.rs`, `gw/relay.rs`, `gw/listen.rs`, `gw/db.rs`.

**Feature.** One folder with one declaration, named for what it does,
not for the service behind it. Its tools carry its name. No feature is
privileged. It can be removed by deleting its folder and its registry
line in the gateway, plus its same-named fake and eval task.
*Today*: memory, spread over `gw/connectors/memory.rs`,
`gw/pages/my_memories.rs`, `gw/pages/memory.rs`, `Gateway.memory`,
`Gateway.remembered` and `runtime/src/recall.js`.

## How a feature shows up

**Surface.** How a feature shows up to someone. Exactly three, one per
audience.

- **Tools**, for the agent: one MCP tool per action,
  `<feature>_<action>`, and the same as `feature.action(input)` in a
  granted agent's script (specs/038). *Today*: `memory.forget`, in `Connector::effects()` of
  `gw/connectors/memory.rs`.
- **Cards**, for the person. A full page is the same card in a larger
  shell. *Today*: the memory card (`/memory-card/{grant}`) and the
  memories page, both from `gw/pages/my_memories.rs`, in `card::page`
  and `card::full_page`.
- **Commands**, for the operator: `sesh <feature> <action>`, served by
  one generic client that asks the gateway what a feature's commands
  are. The admin route is only how a command reaches the gateway. *Today*: `sesh memory forget`
  (`crates/sesh-cli/src/memory.rs`), which posts to `/admin/memory/forget` on
  the admin listener.

**Action.** One read or change a feature offers, declared once,
reachable from any surface, always run by the kernel.
*Today*: "forget a memory" is three handlers, one behind each surface
above; it becomes one.

**Hook.** A moment in sesh's lifecycle a feature may attach to, from a
closed list the kernel owns. Each has a fixed contract.

| Hook | Returns | Today |
| --- | --- | --- |
| before a turn | bounded text, marked untrusted under the gateway's header | memory's profile and recall (`runtime/src/recall.js`); the files block (`relay::files_block`) |
| before a call | "carry on" or "already done"; never changed arguments | none once runs are the core's (`task::already_made`, called from `calls.rs`, becomes the core's own check) |
| after a call | effects only | memory's change sent on `Gateway.remembered` (`task::record_step` becomes the core's run record) |
| session start | effects only | the browser's live window, from `browser.in_use` |
| after a turn | effects only | files handed over (`relay::files_event`); the memory note (`relay::memory_embed`) |
| housekeeping | nothing; runs on a timer | `sweep_approvals` and `retention` in `gw/main.rs` |

## The core's parts

**Kernel.** The unit that runs every action from every surface: it
authorises the actor, derives the owner, gates, audits before a change,
executes and records. It owns the database, the audit log, the secret
store, outbound requests, the approval channel and the model channel,
and hands a feature only narrowed handles.
*Today*: true only for an agent's tool call, in
`calls::handle_from` (`resolve`, `gate`, `attempt`, `execute`,
`record`). Card and admin handlers audit by hand through `pages::audit`.

**Actor.** Who starts an action: an agent (its change may need the
person's approval), the person (a card's button is either their answer to
an ask or the person acting: when they act, no gate applies and the
audit always does) or the operator (the admin token).
*Today*: `CallCx.agent` and `CallCx.scope` for an agent;
`pages::admin_ok` for the operator.

**Run.** The one unit of agent work: one request to the agent from
start to finish. It has who it is for, what started it, a record of
what it called, and one end state. The core owns runs.
*Today*: three things under three names. A chat turn (`relay::turns`,
in memory only), a scheduled run or check (a row of the `tasks` table)
and a long task's piece (`Gateway.runs`, in memory, marks whichever
background run an agent has in progress).

**Run record.** What a run called, entry by entry, with each outcome.
For the owner's activity, never for the audit log.
*Today*: `task_steps`, written by `task::record_step` from `calls.rs`,
for background work only; a chat turn leaves none.

**What starts a run.** Exactly three things.

- A **chat**: the person sends a message. *Today*: `gw/relay.rs`.
- A **schedule**: the clock says so. *Today*: the `schedule` connector
  and `gw/schedule/`.
- A **job**: longer work as a list of steps (specs/093); it holds what
  remains and starts the next run until it is done. *Today*: a long task
  (`long_tasks`, the `task` connector, `gw/task/`), worked in "pieces".

**Scheduler.** The part of the core that starts the runs no message
starts (a schedule's, a job's): one at a time, never during a chat's
run. A peer of the chat relay.
*Today*: `schedule::scheduler`, started in `gw/main.rs`.

**Chat relay.** The part of the core that starts a run from a person's
message.
*Today*: `gw/relay.rs` and `relay::turns::Turns`.

**Index.** Everything a person has that can be found, which the core
runs; a feature declares what it makes searchable. `library` is the
small feature whose tools and commands search it.
*Today*: `gw/index/`, with its kinds named in `index/kinds.rs`
(`memory`, `file`), and `gw/connectors/library.rs`.

**File reference.** An id for one file, issued to one agent, so a
script can pass the file to another tool without its bytes reaching
the model. The core keeps the id, its owner and agent and its expiry,
and asks the feature that issued it for the bytes; a feature declares
the files it can provide.
*Today*: `gw/refs.rs`, and `connectors::file_bytes`, which names each
source (a Paperless document, a browser download, one of the person's
files).

**Port.** An address the gateway listens on. Plumbing inside the core;
"listener" is not a term here.
*Today*: agents on `:7000`, executors on `:7001`.

**Seam.** The one module that reaches a component sesh did not write
(constitution VIII). A rule, not a folder: a feature's own seam lives
in its folder; a seam the core or several features use lives in the
core.
*Today*: `gw/connectors/feeds.rs` is the feeds feature's seam to
Miniflux; `gw/secrets.rs` is the core's seam to Infisical.

## What a call produces

**Result.** What the agent gets: data, plus the gateway's own fixed
words about what sesh did on the side.
*Today*: `memory.show` returns the summary (`connectors::shown`) and
the note `relay::lines::SHOWN`.

**Effect.** What the person gets. The agent causes it but never
authors, sees or addresses it.

- **Informing**: show a card, add a note, attach a file, notify. Never
  blocks. *Today*: the memory note under a reply.
- **Asking**: approve a change, provide a login, make a choice. The
  work waits until the person answers or the ask expires. *Today*: the
  approval of `feeds.add`; a site login's credential card.

**Grant** (specs/039, ADR 0045). A person's own consent at an outside
authority, for one feature and its declared scopes. The core obtains
it on the connect card and keeps it; a feature reaches the service
with it only through `cx.mcp`. Not a card's grant (`card_grants`),
which opens a card.

**Confirmation** (specs/039). An outside service's own question about
one tool call. The core stores it, shows it on its own card and runs
the action again on the person's answer. It is not the action's ask,
and a yes to one is never a yes to the other.

**Session.** Something a feature opens that outlives a call and carries
its own surface.
*Today*: the browser (`gw/browser/session.rs`): the live window appears
when it starts, the agent's calls drive it, and the person can take
over. A session is one run's use of it (specs/126, ADR 0119): it has a
record, a card of its own and an end, after which the card shows where
it ended; the person can stop it and start it again.

**Notice.** News the agent is given in its next result, in the
gateway's words: an ask's outcome, or the person acting in a session.
A change the person makes on a card is not a notice.
*Today*: `notices` in an `execute` reply (`gw/mcp.rs`) carries a later
approval's outcome.

## Words that change

**Spec.** A numbered change under `specs/NNN-*/`. `AGENTS.md` and the
constitution's workflow say "feature NNN" for this today; they will say
"spec NNN".

**Connector.** ADR 0019's word for what is now a feature's tools. It
stays in the code (`Connector`, `CONNECTOR_NAMES`) until the spec's
tasks move it.

**Task, piece, step, check.** Today's words for a job, a job's run,
an entry in a run's record, and a schedule's run that reads a watched
page. "Task" also names the `tasks` table, which holds runs. They stay
in the code until the spec's tasks move them.
