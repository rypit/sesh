# Implementation Plan: Cards in place of links

**Feature**: specs/034-cards-in-place-of-links · **ADR**: 0040 · **Date**: 2026-12-03

## Summary

Every frame sesh adds to a chat becomes a card with one look. One
module holds a card's look; the six cards move onto it. The memory note
becomes a small card with a button. The schedules frame becomes a card
with the schedules page's controls on it, and `schedule.show()` lets a
person ask for it.

Four parts, in this order: A (one stylesheet), C (the memory note),
B (the schedules and tasks card), D (`schedule.show()`).

## Where things live

| What | Where |
|---|---|
| A card's look: the frame rule (`FRAME`), the base style and buttons (`STYLE`, `BUTTONS`), the shell (`shell`, `page`) and its script (`BASE_JS`) | `crates/sesh-gateway/src/pages/card.rs` |
| The pages a frame may show, and the check that each is a card | `pages/mod.rs` (`framed_page`, `every_frame_in_the_chat_is_a_card`) |
| The credential, Google and "Your logins" cards | `pages/credential_card.rs`, `pages/logins_card.rs` |
| The memory card and the note | `pages/my_memories.rs` |
| The approval card | `pages/approve.rs` (`card_page`); its request's markup is `approvals/render.rs`, shared with the full page |
| The live view and its window | `browser/live.rs`, `live_view.html`, `live_control.html` |
| The schedules and tasks card | `pages/schedules_card.rs`, sharing the page's words and rules with `pages/my_schedules.rs` |
| Where the card is added | `schedule/run.rs`, `task/mod.rs`, `relay.rs` |
| `schedule.show()` | `connectors/schedule.rs`, the stub's `[agent:show-schedules]` |

## Design notes

- **The frame rule** moves from `approvals::render::CARD_FRAME` to
  `card::FRAME`, its one definition. `card::STYLE` is the frame rule,
  the base style and the buttons together; a card adds only its own
  rules after it.
- **The base style** is the credential cards' (specs/033 T001, whose
  mock-ups were approved), less what only a form needs (`label`,
  `input`, `code`), which stays in `credential_card.rs`.
- **The approval card's markup** is shared with the full approval page,
  so its class names stay (`go` on the main button). The page-only
  button rules move from `render::CSS` to the page's own style; the
  card's buttons are then the shared ones, with `alt` on the secondary
  ones (no rule on the page, so the page is unchanged).
- **The memory card's markup** is shared with the memories page. Its
  buttons take the shared classes at full size (specs/031 SC-005: at
  least 36 pixels tall); the page keeps its own rules for them.
- **The live view** takes the shared base through its `/*card*/`
  marker; its window takes the shared buttons through a `/*buttons*/`
  marker, so both stay equal to the cards'.
- **The schedules card** reuses the page's handlers for every change,
  at its own address (`/schedules-card/{grant}/act` and `/settings`,
  behind `framed_calls`, as the memory card reaches the memories
  page's), and shares the page's words and rules for a schedule, a
  task, a step and the settings form, so a rule is written once. A
  scheduled result, which carried no frame, now carries the card.

## Constitution Check

- **I, II**: no new route to anything; the card's actions go through
  the schedules page's existing handlers, which derive the owner from
  the grant alone.
- **IV (per-user isolation)**: the card shows and changes only the
  grant owner's schedules and tasks; a focus id that isn't theirs is
  ignored. Negative tests cover it.
- **V (side effects need approval)**: nothing new is done by an agent;
  the person's own controls move from a tab to a frame, with the same
  audit rows. `schedule.show()` is a read.
- **VI**: agent-written text on the card is escaped text, never markup
  or a fixed word (ADR 0038's rule).
- **VIII**: no new component and no new module reaching one.
- **X**: each rule has a test, the negative ones included;
  `every_frame_in_the_chat_is_a_card` checks the whole set of framed
  pages.

No schema change.

## Tests

Unit: `pages::tests::every_frame_in_the_chat_is_a_card`, the note's
tests, `browser::live::tests::the_view_is_a_card_like_the_others`, the
credential and logins cards' tests, the schedules card's tests beside
the memory card's, `schedule::tests`, `task::tests`, the relay's, the
connector's `show` test, `every_method_declares_its_effect`, the stub's
step. Stack: `schedule_stack`, `task_stack`, `memory_stack`,
`browser_stack`, `agent_stack`. Screenshots inside Open WebUI on a stub
stack, light and dark, one at 358 pixels wide.
