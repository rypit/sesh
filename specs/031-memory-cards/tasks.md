---
description: "Task list for feature 031: memory cards in the chat"
---

# Tasks: Memory cards in the chat

**Input**: `specs/031-memory-cards/` (spec, plan)

**Tests**: required (constitution X); each is written before the code it checks.

## Part 1: the frames (US3)

- [x] T001 Tests first, then `webui.rs`: the policy allows frames from the approvals address only and a script's requests to Open WebUI only; `IFRAME_POLICY`; Compose sets both.
- [x] T002 Tests first, then `doctor/webui.rs`: `webui-features` fails on either policy being another.
- [x] T003 Tests first, then `sesh-core` and `config.rs`: `webui_origins` is origins and nothing else; derived from `approvals_base_url` unless said; `sesh up` writes it into the gateway's settings.
- [x] T004 Tests first, then `pages/mod.rs`: `framed_page` and `who_may_frame`; each framed page names Open WebUI, every other page refuses every frame.
- [x] T005 Stack: `agent_stack` (Open WebUI's header; the card's rule) and `secrets_google_stack` (the approval page refuses frames).
- [x] T006 Browser check on a running stack: a previewed page's requests, a frame in a reply's text to one of Open WebUI's files, the card inside Open WebUI, and the card framed by another site.
- [x] T007 ADR 0037, the architecture document, `AGENTS.md`, the README.
- [x] T008 `make check`.

## Part 2: the cards (US1, US2)

- [x] T009 Schema step 9: the history of a memory's changes (who, when, where; no text), removed with the memory.
- [x] T010 Tests first, then the store and `connectors/memory.rs`: each change records its event; recall, the profile and the block before a turn carry text alone.
- [x] T011 Tests first, then `pages/my_memories.rs`: the page for a frame, opened by a one-hour grant bound to the person and the page; edit, forget, profile; audited first, with no text; height reported, nothing the chat page sends acted on.
- [x] T012 `memory.show()`: a read that returns nothing about the memories and adds the frame to the owner's chat turn; the note opens the card.
- [x] T013 The eval and the stub's scripts; `memory_stack`.
- [x] T014 Browser check; the architecture document, `AGENTS.md`, the README; `make check`.

## Part 3: the live view as a card

- [x] T015 Test first, then `browser/live.rs` and its pages: the live view is a card like the approval and the memory cards (one frame rule, `approvals::render::CARD_FRAME`; the same buttons, heading, dark colours and height report); the window it opens uses the same buttons and colours.
- [x] T016 Browser check on a running stack: the live view inside Open WebUI beside another card.
- [x] T017 Test first, then `browser/live.rs` and its pages: the card and its window say the agent's display name (sent by the gateway once the grant is proved, written as text), and "the agent" until it arrives; `browser/live.rs` is a place specs/024's contracts/pages-and-cli.md lists as showing it, and `principles.rs` allows it there.

## Dependencies

T001 → T002; T003 → T004 → T005 → T006 → T007 → T008; part 2 follows part 1; part 3 follows part 2.
