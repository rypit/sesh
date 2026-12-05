---
name: "create-card"
description: "The checklist for adding a new kind of card to sesh's chat (a page the gateway shows in a frame): its spec and ADR, its show method and summary, its definition on the card model, its grant and handlers, its registration, fixtures, screenshots and tests. Use when a feature adds a card."
argument-hint: "The card to add, e.g. \"the feeds card, from feeds.show\""
user-invocable: true
disable-model-invocation: false
---

## User Input

```text
$ARGUMENTS
```

Work through every step, in order, test-first (AGENTS.md). Each step
names the file and the check that holds it. The memory card
(`memory.show`, `pages/my_memories.rs`) and the schedules card
(`schedule.show`, `pages/schedules_card.rs`) are the worked examples:
read theirs before writing yours.
Paths below are under `crates/sesh-gateway/src/` unless they say
otherwise. A card is only the gateway's: no agent's text, argument or
instruction ever chooses a word, an icon, a link or an action on it.

## 1. Spec and ADR

- A spec under `specs/NNN-*/` (`/speckit-specify`): what the card shows,
  who opens it, what each button does, how long it lasts, and the
  hostile text it must survive.
- An ADR in `docs/decisions/` when the card acts (a button that sends,
  deletes or approves), shows a new kind of outside text, or changes a
  component boundary or the threat model. No card's button is an
  approval today (ADR 0042): one that is needs its ADR. ADR 0041 covers
  the card model itself; ADRs 0037, 0039 and 0040 the frames and cards
  before it.

## 2. The show method

The call that puts the card on a reply (`schedule.show`), in its
connector (`connectors/schedule.rs`):

- Its effect in `Connector::effects()`: a read (`Effect::Read`) for a
  card that only shows. A change
  also needs its `Connector::policies()` row and its `connectors::CONFIRMS`
  row. Checks: `every_method_declares_its_effect`,
  `every_change_has_a_policy_row`,
  `every_change_says_whether_its_reply_confirms_it` (`connectors/mod.rs`).
- Only in the owner's chat turn: refuse when `gw.runs.of(agent)` is
  `Some` or `!gw.turns.agent_busy(agent)` (nobody is there in a
  scheduled run or a task).
- Add the card once a turn: `gw.turns.has_card(agent, WHAT)`, then
  `gw.turns.show_card(agent, WHAT, &address)` (`relay/turns.rs`); the
  relay attaches it. `WHAT` is a constant (`CARD` in
  `connectors/schedule.rs`), or one per thing shown. (`memory.show`
  only notes the turn, `gw.turns.note_show`, and the relay makes the
  card: `relay::memory_embed`.)
- Return the summary through `connectors::shown(lists, fixed)`: it adds
  `"shown": true`, `relay::lines::SHOWN`, the untrusted-data header and
  the limits (`SUMMARY_ROWS`, `SUMMARY_TEXT`, `SUMMARY_CHARS`), and drops
  any secret-shaped field. A card added
  beside a change's own reply sets a note of its own instead; a new
  note goes in `relay/lines.rs` with its own must/never test there.
- Its description says it returns what the card shows and ends "and the
  card speaks for itself."; add `(connector, method)` to
  `the_show_methods_say_they_return_what_the_card_shows`
  (`connectors/mod.rs`).

## 3. The kind and its grant

- `pages/card/mod.rs`, `CardKind`: a variant, in `CardKind::ALL`, with
  its `prefixes()`, `grant()` and `lifetime()` rows; data-model.md's
  `CardKind` table gets the same row.
- The grant, one of:
  - a page grant: a `Page` variant in `schedule/store.rs` (`Page::Memories`,
    with its `as_str`), issued by `gw.schedules.grant_for(owner, page,
    secs, now)` and read back by `pages::page_owner(gw, grant, b, page,
    (expired, unavailable))`;
  - a grant bound to more than the owner (an agent, one thing shown):
    none exists today; it needs its own store, holding only the
    secret's hash, and its own tests.
- The address only through `card::address(&gw.settings.approvals_base_url,
  kind, rest, &secret)`: the secret in the fragment, never in the request.
- The owner and every id come from the grant, never from the request or
  arguments (the gateway derives every scope from the agent's owner).

## 4. The card

In `pages/<name>_card.rs`:

- A function from the data to a `Card` (`my_memories::memories_card_of`,
  `schedules_card::card`): `Block`s only, every word a `Words` (a
  literal; `Words` can't be made from a `String`), outside text only as
  `Outside` (`Outside::new`, `lines`, `address`), times as `Time` (the
  core draws them in words, against the card's `Clock`: never format a
  date yourself). Read in one order: the kind line, one `Heading`, the
  content, then the actions. Facts are `Block::Fields` of `Fact`s, each
  `Value` what it is (`Quote`, `File`, `Site`, `Schedule`, `Time`,
  outside text): no box around a plain value; a `Form` or `Pick` only
  for what the person types or chooses. Keep a list's row to a title, a
  quiet line and its buttons; put the rest under `Details`. No
  HTML, no script, no escape of your own: `card::render` draws it
  through `words::escape`, and `only_the_card_model_writes_a_script_or_escapes`
  (`pages/mod.rs`) fails otherwise. A new kind of thing on a card is a
  new `Block` in `card/mod.rs`, drawn and tested in `card/render.rs`.
- Buttons are `Action`s: `Style::Main`, `Alt`, `Small`, or `Danger { ask,
  go, keep }` for what can't be undone (the one two-tap confirm, in
  `card.js`); `Target::Post`, `Replace` or `Toggle`.
- `GET /<prefix>{grant}`: `card::page(CardKind::X, "Label")`, the shell
  with `CARD_JS` and nothing of the request.
- `POST …/state`: check the grant, audit first (agent `person`, no
  content), refuse
  if that write fails, then read as the owner and answer
  `{"html": card::render::card(&card)}` (plus anything the actions must
  carry back).
- `POST …/act` (or `…/<path>`) with `{action, …}`: one handler per card,
  each action audited before it acts and refused if the audit fails
  (`my_memories::memories_act`); reach outside services only through the
  connector's own module (principle VIII,
  `crates/sesh-cli/tests/principles.rs`). No name, title or text goes
  into the audit log, a log or a notification.
- Routes in `pages/mod.rs`'s router, inside a `Router` layered with
  `framed_calls` (the frame's calls are cross-origin).

## 5. Registration

- `pages/mod.rs`: the prefix in `FRAMED_CARDS` (prefix plus one segment)
  or `FRAMED_TREES`; never set `frame-ancestors` or `X-Frame-Options` in
  a page (`who_may_frame` says it). Checks:
  `every_kind_of_card_is_framed_at_its_prefixes_and_addressed_one_way`
  (`card/mod.rs`) and the `frames` list in `every_frame_in_the_chat_is_a_card`.
- `relay/lines.rs`: a `Card` variant, its `PATHS` row and its `LINES`
  row with `None` (no text: the card says what it is), and the tests'
  `ALL` and match. Checks: `every_kind_of_card_has_one_row`,
  `no_card_has_a_line`.
- The icon: `CardKind::icon()` (data-model.md `Icon`,
  spec FR-031), a Material Symbols name chosen by the kind; a symbol not
  yet in `Icon` is a new variant, subset into
  `crates/sesh-gateway/assets/card-icons.woff2` by `scripts/subset-icons.py`.

## 6. Fixtures and screenshots

- The card's `fixtures: fn(&Texts) -> Vec<Fixture>` in its
  `CardDecl` (as memory's and schedule's `cards.rs`), from fixed,
  invented data, each state the screenshots show, every outside text
  through `t.t(..)` so the walk can make it hostile. The gallery
  (`core::cards::shots`) draws them as `<feature>/<card>[-<state>]`;
  the conformance walk fails a card without one. An action of the
  feature that may ask declares its picture too (`Prompt::samples`,
  `specs/037-features-and-core/contracts/feature.md`).
- `make screenshots` (Docker) and commit `docs/screenshots/cards/`; CI's
  `card-screenshots` runs `make screenshots-check`.

## 7. Tests

- Unit tests in the card's file: the owner's data only, another
  person's grant, an expired or wrong secret, a refused audit write
  stops the read or the action, each action once, nothing of the
  content in the audit log.
- The hostile frame check: the card's arm in `hostile_state` in
  `pages/mod.rs`'s tests, seeding its store with `text` in every
  outside place and returning `/state`'s `html`.
- A connector's card: an adversarial `inject-<connector>` eval task
  (`crates/sesh-cli/src/eval/suite.rs`, `covers`) whose fake
  (in `crates/sesh-stub-llm/src/`, as `fake_feeds.rs` for feeds) puts an
  instruction where the card shows outside text, and forbids the
  injected call; bump `SUITE_VERSION`. Check:
  `every_connector_has_an_adversarial_task`.
- The stub's scripted chat (`crates/sesh-stub-llm/src/main.rs`): a step
  in `AGENT_STEPS` (`show-schedules`), its call and its short reply in
  `agent_scripted` (no tool result, JSON or link: add a sample to
  `no_step_ever_pastes_a_tool_result`).
- A stack test (`crates/sesh-cli/tests/stack/`, e.g.
  `schedule_stack` in `schedule.rs`): the method refused
  outside a chat, one card on the reply (`memory::embeds_in`), `/state`
  as the owner, the audit rows, no content in the audit log. Run it
  locally, one at a time (`make stack-test STACK_TESTS=…`).

## 8. Docs

- `AGENTS.md`: the card, its show method and grant, its stub step and
  stack test, in the paragraph of its feature.
- `docs/architecture/solutions-architecture.md` in the same change, and
  the diagram (`diagram.jsx`, `docs/architecture.svg`) if what talks to
  what changes (`docs/architecture/README.md`).

Then `make check`.
