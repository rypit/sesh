# 0040. Every frame in the chat is a card; a person's schedules and tasks are a card there

- **Status**: Accepted; amended by 0117
- **Date**: 2026-12-03
- **Feature**: specs/034-cards-in-place-of-links
- **Supersedes / Amends**: ADR 0029 (the person's schedules are set on their page or its card, no longer only on the page); ADR 0037 (the note under a reply is a card; the schedules frame is a card)
- **Amended by**: ADR 0041 (decision 1: a card's look and script are the one card model in `pages/card/`, its style on Open WebUI's theme variables, in place of `pages/card.rs`; decision 7: `schedule.show()` returns a summary of the schedules and tasks the card shows); ADR 0043 (decisions 3, 20, 30: the schedules page is the card in a larger shell; `schedule.show()` works in any run; `/frame/{grant}` is not kept, since no old card address gets an alias)

## Context

sesh adds pages of its own to a chat as frames (ADR 0037). Six are
cards: the approval card, the memory card, the live view, a site login
card, the Google card and "Your logins". Two are still a line with a
link. The schedules frame under the gateway's own notes on a schedule,
a task's result and a "task started" line says "Manage your schedules"
and opens the
person's schedules page in a new tab; the note under a reply that
changed memories says what changed and has a link, "See what I
remember", that puts the memory card in its place.

The cards don't share a look either. The credential cards have their
own stylesheet and button classes; the approval card, the memory card
and the live view each have their own rules, and only the frame's
border was shared (`approvals::render::CARD_FRAME`).

## Decision

1. **One look for every card.** `pages/card.rs` holds the frame rule,
   the base style, the buttons and the shell every card uses. It is
   the only definition of the frame rule. Buttons follow one
   convention: a plain button is the main action, `.alt` is
   secondary, `.sm` is small, and `.danger` then `.sure-go` mark a
   thing that can't be undone, which takes a second tap in place (a
   frame can't ask with a dialog). A test,
   `every_frame_in_the_chat_is_a_card`, fetches every page
   `framed_page` accepts and checks that it carries the frame rule and
   the base style and holds no link.
2. **The memory note is a card**: "Memory", one line with the count
   and the agent's display name, and a button that puts the memory
   card in its place. Its address, its query and its grant are
   unchanged; the count and the name stay shown, never trusted.
3. **A person's schedules and tasks are a card**
   (`/schedules-card/{grant}`, `pages/schedules_card.rs`). Under a
   scheduled result and the gateway's notes on a schedule it shows that
   schedule first, under a task's result that task, and after a "task
   started" line everything; a scheduled result, which carried no frame
   before, now carries the card. The id in its address is a hint for
   what to show first, looked up as the grant's owner and ignored if it
   isn't theirs. It has the page's controls: pause, resume, extend and
   cancel a schedule, cancel a task or delete its record, add a task's
   login, and the person's notification settings. Its words and rules
   are the page's, shared, not copied. Every change goes through the
   page's own handlers, which the card reaches at its own address
   (`/schedules-card/{grant}/act` and `/settings`, as the memory card
   reaches the memories page's), because a card's calls come from a
   frame with no origin and only a card's routes answer one; so it is
   checked and audited exactly as on the page. A task's login card
   asks there too.
4. **The grant and what it allows are unchanged.** The card is opened
   by the same schedules page grant (`Page::Schedules`), bound to that
   person, its secret in the address fragment and kept only as a hash.
   It keeps its 30 days, unlike the hour the memory and logins cards
   get: a scheduled result is read long after it is posted, and the
   same grant already opened the same controls on the page, in a tab.
   The card can do nothing the page couldn't. An expired or wrong grant
   gets one answer: "This card expired. Ask your agent to show your
   schedules, or open a newer message."
5. **Who may frame it** is the rule every card has: only the
   install's Open WebUI (`pages::who_may_frame`). The chat page can't
   read the frame or its address fragment, as it couldn't read
   `/frame/`'s.
6. **`/frame/{grant}` stays** and serves the same card, so the frames
   in messages already in people's chats keep working. A task waiting
   for a login keeps its login card (`/task-login/…`, ADR 0039).
7. **A person can ask for the card.** `schedule.show()` is a read with
   no arguments that returns nothing about any schedule. It works only
   in the owner's chat turn, and has the gateway add the card to that
   turn's reply, once, as `memory.show()` and `browser.logins()` do.
8. **Every word on the card is the gateway's**, except a schedule's
   name and request, a task's title and request and a step's summary,
   which are escaped text set apart, never markup, never a heading's
   fixed words, a label or a button (ADR 0038's rule). Agents are named
   by their display name.

## Consequences

- A person pauses, extends or cancels a schedule, or cancels a task,
  where its result is, without leaving the chat.
- The schedules page and the memories page still work, but nothing in
  the chat links to them any more; the operator's `sesh memory link`
  still prints the memories page's address.
- Controls that change something are in a frame for 30 days where they
  were a tab away for 30 days. A person can't read a frame's address;
  they rely on the chat showing only sesh's frames (ADR 0037, ADR
  0039), and a cancel takes a second tap.
- A new card uses `card::shell` (or `card::page`) and adds only its
  own rules; a new framed page must be a card, or the test fails.

## Alternatives considered

- **An hour's grant for the schedules card**, like the memory and
  logins cards. Rejected: a result read the next day would show a dead
  card, and the 30-day grant already opened the same controls.
- **Keep the link and open the page in a tab.** Rejected: it is the
  friction this feature removes.
- **Remove `/frame/`.** Rejected: messages already in people's chats
  hold it.
