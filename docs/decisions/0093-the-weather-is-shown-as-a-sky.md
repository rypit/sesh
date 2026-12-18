# 0093. The weather is shown as a sky: a block of the card model, and a forecast keeps what it showed for a day

- **Status**: Proposed
- **Date**: 2026-12-18
- **Feature**: specs/097-weather-cards
- **Supersedes / Amends**: amends ADR 0041 (the card model gains a
  block with a stylesheet of its own, as the live view has); amends
  ADR 0043 d14 (`weather` keeps something)

## Context

The owner asked for the weather on cards that "look very pretty.
Potentially with subtle animations, inspired by the iOS weather app".
`weather` had one read and no card, and kept nothing. A card in sesh
is a `Card` of blocks from a closed set, drawn only by `render.rs`,
styled only by `style.css`, with no script of its own, no link, no
style attribute and no picture (ADR 0041); a card is drawn later than
the call that showed it, from the owner's rows, by a grant that names
at most an id. None of the blocks can draw a sky, `style.css` has 276
bytes left under its limit, and the tool list has 45.

The owner is also thinking of leaving Open WebUI. What is built here
must not lean on it.

## Decision

1. **A forecast is shown.** `weather.forecast` returns, with its
   result, an informing effect that shows its card, in any run. It
   gains no argument and `weather` no tool. The core's rules decide
   the rest, as for every card: once a run, a reply's limit, a
   background run's card on its posted result.
2. **`weather` keeps what it showed, for a day.** One row a call in a
   table of its own, the owner's alone: where and what was asked, the
   place found and the numbers that came back, and when. The card is
   drawn from that row, so it shows what the agent was told and says
   when it was read; a draw reaches no outside service. Rows older
   than a day are removed by the feature's housekeeping. The action
   stays a read: the row is its own answer kept for its card, and
   nothing of the person's is changed. Neither the place nor its
   coordinates are in the audit log, a card's address or a run's
   record, as before.
3. **The card model gains `Block::Sky`.** It is the core's and names
   no feature: a scene from a closed set (seven kinds of weather, by
   day or night), the place as outside text, numbers, the gateway's
   words and icons from the closed set. `render.rs` places each day's
   bar by one of twenty-one classes, so there is still no style
   attribute.
4. **The sky's rules are a stylesheet of their own**, `sky.css`,
   carried only by the shell of a card whose declaration says it
   draws a sky (`CardDecl.sky`), as only the live view carries
   `live.css`. The walk fails a card that draws a sky undeclared. The
   sheet has no `url(` and no `@import`.
5. **What moves is CSS**, inside
   `@media (prefers-reduced-motion:no-preference)`: no script, no
   picture, no canvas. A person who asked for reduced motion gets the
   same card, still.
6. **The weather's icons are nine more glyphs of the cards' font**
   (Material Symbols, made by `scripts/subset-icons.py`), not emoji
   and not a second font.
7. **One request, a little wider.** The seam asks Open-Meteo for the
   current weather and twelve hours with the days, and checks their
   units as it checks the days'. The result gains `now`; the hours are
   on the card only.
8. **The card credits the data**: "Weather data by Open-Meteo.com"
   (CC BY 4.0).

## Alternatives considered

- **A live card** (the draw asks Open-Meteo): always current, and
  nothing kept. But each view of a chat would send the place out
  again, a draw would fail when the service does, a card would
  disagree with the reply above it, and the place would have to ride
  in the card's address or be kept anyway. A refresh button is the
  smaller step toward it, later.
- **A card only when asked** (`weather.show`, or a `show` argument):
  the agent chooses. A tool or an argument costs words the list has
  no room for, and a small model would have one more thing to get
  wrong. If a card with every forecast proves noisy, an argument is
  the thing to add.
- **The rules in `style.css`**: nothing declared, but past the sheet's
  limit, and paid by every card.
- **Emoji for the weather**: no font work, and at home on an iPhone;
  but drawn differently on every device, and not at all in the
  screenshots' browser.
- **A script that draws the sky** (canvas, Lottie): richer; but cards
  carry no script of their own, and it would be the first.
- **A week on every card**: fuller, like the app that inspired it; but
  the card would then say more than the agent was told. The agent
  asks for up to seven days today.

## Consequences

- A place a person asked the weather of is on the home server for a
  day, under their owner alone, where before nothing was kept.
- A `CardDecl` says whether it draws a sky; ten declarations say no.
- The tool list is 34 bytes from its limit, and `style.css` 230.
- The live service could not be reached where this was written; the
  request's new parameters are from Open-Meteo's documentation, and a
  real install is their check.
- Nothing here depends on Open WebUI but how any card reaches the
  chat: the card is the gateway's own page.
