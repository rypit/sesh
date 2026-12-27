# Contract: a card frame and the page

Cards are the gateway's pages on the approvals origin, framed by the
chat app with `sandbox="allow-scripts allow-forms allow-popups"` (never
`allow-same-origin`), so a card has no cookie and no origin of its own.

## From the card (`card.js`) to the page

| Message | When | Page does |
|---|---|---|
| `{type: "sesh:height", height}` | on load and on every size change | sets the frame's height (capped at the viewport's) |
| `{type: "sesh:answer", code}` | a press on an ask's or a confirmation's button | posts `code` to `/api/answers` with the sign-in; on 204 nothing more (the gateway's `card` event reloads the frame) |

The page accepts a message only when `event.source` is the
`contentWindow` of a frame it made for a card, and only these two
types, with `height` a finite number and `code` at most 64 characters
of `[A-Za-z0-9_-]`. Anything else is ignored.

## From the page to the card

Nothing is posted. The frame's `color-scheme` follows the page's
theme; the card reads its times' zone from its own browser context.

## Outside a frame

A card opened on its own (a person's page from `sesh card`) has no
parent: a press on an ask says "Open this card in your chat to answer
it", as today (`card.js`).

## Replaced

Open WebUI's `iframe:height` and `input:prompt:submit` messages, and
the core's fixed answer line typed into the chat (`answers.rs`), go.
