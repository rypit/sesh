# 0048. An agent is listed a schema without text and list bounds

- **Status**: Accepted
- **Date**: 2026-12-10
- **Feature**: specs/047-shorter-tool-list
- **Supersedes / Amends**: ADR 0043 (what an agent is shown of an action's arguments); ADR 0044 (decision on the listed tool: its schema)

## Context

An action's arguments are one Rust type. The core derives a JSON
Schema from it (`core/input.rs`), the kernel checks every call against
that schema and deserialises into the type, and the same schema is
what each surface shows: an agent's tool list, the operator's commands
and the executor's stubs. `core/input.rs` says why: "One type, so what
the agent is shown and what the handler reads cannot disagree."

Every turn of every run carries the agent's whole tool list, and the
runtime counts it against the model's window before the conversation
(specs/030). Measured on 2026-12-10 for an agent granted every
feature: 85 tools, 47,788 bytes, 63% of it input schemas, against a
bound of 48 KiB raised three times in a month (ADR 0047,
consequences). In a 32,000-token window the list is half the window.

In those schemas `minLength` appears 157 times, `maxLength` 180 and
`maxItems` 32: 5,536 bytes, 12% of the list. Almost every one is a
guard for the gateway (a title of at most 300 characters, an id of at
most 200), not something a model chooses a tool by or plans a call
around. The contract every feature follows requires them: every
string and list is bounded.

So the guard and the listing pull against each other: the rule that
keeps handlers safe makes every turn dearer.

## Decision

1. **An agent's tool is listed with the action's schema less
   `minLength`, `maxLength` and `maxItems`**, at every depth. Nothing
   else differs: the same arguments, types, descriptions, `required`,
   `enum`, `minimum`, `maximum` and `items`.
2. **The listed schema is derived, in one place in the core, from
   the schema derived from the type.** No feature writes it, names it
   or can change it. There is still one type.
3. **The kernel checks the full schema, as before**, for every actor
   and surface. The listed schema is used for nothing but the list:
   not for checking, not for the operator's commands, not for the
   executor's stubs.
4. **The listed schema only ever leaves a bound out.** It never adds
   an argument, widens a type, drops a `required`, a choice or a
   range, or says anything the kernel does not enforce. What an agent
   is shown is therefore always something the kernel accepts in
   shape; the only new way for a call to be refused is a text or a
   list past a bound the agent was not shown.
5. **A refusal for a broken text or list bound names the argument
   and the bound**, in the core's fixed words with the schema's
   number ("input.text is too long: at most 2000 characters"). The
   number is the type's, never an argument's value; the audit log's
   reason stays the fixed word it is today.
6. **Number ranges and fixed choices stay listed.** A model plans
   around them (`limit`, `days`, `minutes`, a layout's name), and
   they are 60 keywords in all.
7. **A bound a model must plan around is said in the tool's words**
   ("at most 500 cells"), by the feature, under the tool-words
   contract (`specs/047-shorter-tool-list/contracts/tool-words.md`).
8. **The check that keeps this true is over the registry**: every
   listed tool compared with its action's full schema (decision 1 and
   4), and no listed schema holding a text or list bound.

## Consequences

- The list is 5,536 bytes shorter with no feature changed, and each
  new feature's bounds cost nothing on the list.
- "What the agent is shown and what the handler reads cannot
  disagree" now reads: they cannot disagree in shape, and the agent
  is shown less than is checked. `core/input.rs` says so.
- An agent can send a text too long where before a client that
  validated against the listed schema might have stopped it first.
  The kernel refuses it before anything runs, as it always has; the
  refusal is audited as today. No guarantee rests on a client's
  validation, and none did.
- A model learns a text's bound from a refusal, at the cost of one
  call, unless the tool's words say it. Refusals of this kind were
  already possible; they now say the number.
- The executor's stubs keep the full schema. If a later change lists
  an agent granted scripts only `execute`, what a script's author is
  shown is decided there.
- No principle changes: no scope, approval rule or boundary moves,
  and the constitution is not amended.

## Alternatives considered

- **Leave the bounds off the types**: shortest, and wrong; the
  bounds are the gateway's guard, and the walk requires them.
- **Drop number ranges too**: 800 bytes more, but a model does plan
  around a limit, and a per-argument list of which ranges matter is
  a second thing to keep right.
- **A hand-written short schema per action**: the two would drift;
  one type is the point (decision 2).
- **Keep the list as it is and raise the bound again**: every
  feature since `google_mail` has done so; the cost is paid on every
  turn by every model.
- **List tools on demand, or only `execute`**: changes what tools an
  agent has in a turn, not how they are worded. Out of scope here
  (specs/047, Assumptions).
