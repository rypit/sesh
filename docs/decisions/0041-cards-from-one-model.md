# 0041. Cards from one model, on Open WebUI's theme, and what they show the agent is the agent's too

- **Status**: Accepted; decision 2 superseded by 0043
- **Date**: 2026-12-04
- **Feature**: specs/035-cards-from-one-model
- **Supersedes / Amends**: ADR 0037 (decision 7: `memory.show()` returned nothing about the memories), ADR 0039 (`browser.logins()` returned nothing about them), ADR 0040 (decision 1: the card's look and script; decision 7: `schedule.show()` returned nothing about any schedule)
- **Amended by**: ADR 0042 (decisions 1, 3: `calendar.show`, the agenda and draft cards go, and Send is no longer an approval); ADR 0043 (decisions 4, 5, 10, 20: a card's buttons are actions the kernel runs and audits, card kinds and fixtures come from the features' declarations, and a show method works in any run)

## Context

sesh shows nine cards in an Open WebUI chat. Three show a person's
data (memories, schedules and tasks, stored logins), and the methods
that put them up return nothing about it, so after "what do you
remember?" an agent can't act on "forget the second one" without
another call. Each card is written by hand: the research inventory
(specs/035 `inventory.md`) counts six copies of the same script, four
two-tap confirms, seven address builders and two escape functions,
only one of which marks hidden characters. The cards' style is sesh's
own, and they are dark only when the person's operating system is,
whatever they chose in Open WebUI. The next cards (the calendar, a
mail draft) are the first to show third-party text.

Open WebUI (v0.13.5) keeps a person's theme in their browser and sends
nothing into a frame. Its colours are CSS variables, its operator
customises them in `/static/custom.css`, and a frame's
`prefers-color-scheme` follows the frame element's `color-scheme`
(specs/035 research R5–R7).

## Decision

1. **What a card shows the person, the agent is given too.** A method
   that adds a card showing the person's data (`memory.show`,
   `schedule.show`, `browser.logins`, the new `calendar.show`, and
   `mail.draft` in the owner's chat turn) returns a bounded summary of
   it: outside and agent-written parts inside the untrusted-data
   envelope, no secret or login (`browser.logins`: host names only),
   and a note: the card shows the person this; use it, but don't
   describe, list, link to or repeat it; a short reply is enough. Cards
   that ask or act keep returning their call's result.
2. **One card model.** A card is a typed tree from a closed set of
   blocks (specs/035 data-model.md), rendered to HTML in one module of
   `pages/card/`, run by one script (`CARD_JS`, data attributes, the
   page's nonce). The gateway's words are `Words` (`&'static str` or a
   fixed template with typed slots); everything else is `Outside`,
   which can only be shown through the one escape (today's approval
   rule: escaped, hidden and direction characters marked, isolated)
   and can never be a label, button, attribute or link. Routes, grants,
   handlers and audit rows don't change.
3. **No template library.** maud, askama and others were weighed
   (specs/035 research R2). The escape has to be sesh's own and the
   renderer is about 200 lines, so nothing is adopted (constitution
   VIII). maud is the choice if one is wanted later.
4. **The cards' style is built on Open WebUI's theme variables** and
   its control sizes, with its defaults as fallbacks. sesh ships an
   operator stylesheet, `custom.css`: `sesh init` writes the default
   into the data directory once (the rule
   `html.dark iframe{color-scheme:dark} html.light iframe{color-scheme:light}`),
   and from then on it is the operator's file. Compose mounts it
   read-only into Open WebUI at `/app/build/static/custom.css` and into
   the gateway, which serves the same bytes to cards at `/theme.css` on
   the approvals listener (`style-src 'self'`). Cards follow the
   person's light or dark choice live, and an install-wide theme set in
   that file reaches Open WebUI and the cards alike. Who may frame a
   card doesn't change (ADR 0037). The variable names join the Open
   WebUI upgrade checklist, and `sesh doctor`'s `webui-features` fails
   if a pinned version lacks them.
5. **Send on the mail draft card is the person's approval of that
   draft.** The card shows the draft as read from Gmail; Send carries a
   digest of what was shown; the gateway re-reads it, refuses if it
   changed, writes the row an approved `mail.send` writes (decided by
   the owner, on the card) before acting, and sends the stored draft,
   once. No standing rule is offered. Discard is audited first and
   deletes the draft. This is a second way the person says yes to a
   send (constitution V: a human yes on the exact action).
6. **Every card shows an icon of its kind**, from Material Symbols
   (Apache-2.0), subset to the icons in use and committed with its
   licence and source; the gateway serves it (`/card-icons.woff2`,
   `font-src 'self'`); no CDN. The icon is chosen by the card's kind
   (an approval by the connector asking), never by an agent.
7. **Screenshots of every card are in the repository.** Each card kind
   has mock fixtures; `make screenshots` renders them without the stack
   and photographs them in a pinned browser image, at desktop and phone
   widths, light and dark, into `docs/screenshots/cards/<connector>/`.
   The person commits them with the change; CI regenerates them in the
   same image and fails on a difference. Nothing commits them but a
   person.

## Consequences

- An agent can act on what a card shows without another call; it
  spends a bounded number of tokens on each summary.
- A new card is a definition and its handlers; the `create-card` skill
  lists the steps. Outside text on a card is safe by type, not by
  care.
- Cards look like Open WebUI and follow its light or dark setting. A
  person's own colours (two-colour themes, OLED black, "Her") reach a
  card only as plain light or dark.
- The operator's stylesheet can change how a card looks, including
  what it appears to say; it is the operator's trusted configuration,
  never written by sesh at run time, an agent or a card, and it can't
  run script (the cards' policy allows only the nonce'd script).
- An Open WebUI upgrade that renames its theme variables fails the
  doctor's check rather than silently un-theming the cards.
- Screenshots need Docker to regenerate locally; CI is the judge.

## Alternatives considered

- **Show methods keep returning nothing.** Rejected: the agent loses
  the thread of the conversation the card is part of.
- **A JSON card description drawn by JavaScript.** Rejected (research
  R1): it moves the escape and the words rule out of Rust and out of
  reach of Rust's tests.
- **Link Open WebUI's built stylesheet, or adopt a CSS framework.**
  Rejected (research R6): hashed file names, size, churn, and still no
  per-user colours; a framework would be overridden to look like Open
  WebUI anyway.
- **Ask Open WebUI for the theme over `postMessage`, or adopt its MCP
  Apps bridge.** Not possible for a URL embed today; the bridge is a
  larger boundary change.
- **The draft card only shows the draft.** Rejected by the person: it
  puts the same draft on two cards in a row.
- **A bot commits regenerated screenshots.** Rejected: commits made
  with the workflow's token start no CI, need write access and fail
  for forks.
