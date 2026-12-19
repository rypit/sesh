# 0093. A forecast is shown on a plain card: a block of the card model, drawn live, falling back to what the forecast kept for a day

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
at most an id. None of the blocks can draw a forecast's hours and
ranges, `style.css` has 276 bytes left under its limit, and the tool
list has 45.

Two sets of mockups were drawn. The first painted each card as a sky
(a gradient by weather and by day or night, with rain, snow, clouds
and stars moving across it). The owner: "Those are great but a little
too graphically heavy. Let's keep the "card aesthetic" and maybe ditch
the image backgrounds. Icons are ok though! Keep a dister rams
philosophy". The second was a plain sesh card, and the owner said yes
to it.

The owner is also thinking of leaving Open WebUI. What is built here
must not lean on it.

## Decision

1. **A forecast is shown when the agent asks.** `weather.forecast`
   takes an optional `card` flag, described to the agent as "Only if
   they asked about the weather." With it true, the action returns,
   with its result, an informing effect that shows its card, in any
   run; without it, it shows nothing and keeps nothing. `weather`
   gains no tool. The owner asked for this: a card only when the
   person asked about the weather, with the agent choosing. The
   core's rules decide the rest, as for every card: once a run, a
   reply's limit, a background run's card on its posted result.
2. **`weather` keeps what it showed, for a day, and the card is
   live.** One row a call in a table of its own, the owner's alone:
   where and what was asked, the place found and the numbers that came
   back, and when. Each draw asks Open-Meteo again for what the row
   asked and shows that, read now; if the call fails, it shows the
   row's numbers and when they were read. The owner chose live
   ("Live would be cool"), knowing that each view sends the
   coordinates out again and the card can differ from the reply above
   it. The same
   question again in a run replaces the row and shows the same card.
   Rows older than a day are removed by the feature's housekeeping.
   The action stays a read: the row is its own answer kept for its
   card, and nothing of the person's is changed. Neither the place nor
   its coordinates are in the audit log, a card's address or a run's
   record, as before.
3. **The card model gains `Block::Forecast`.** It is the core's and
   names no feature: the place as outside text, numbers, the gateway's
   words and icons from the closed set. `render.rs` places each day's
   bar by one of twenty-one classes, so there is still no style
   attribute.
4. **Its rules are a stylesheet of their own**, `forecast.css` (about
   3 KB), carried only by the shell of a card whose declaration says
   it draws a forecast (`CardDecl.forecast`), as only the live view
   carries `live.css`. The walk fails a card that draws one
   undeclared. The sheet has no `url(`, no `@import` and no gradient.
5. **It looks like every sesh card**: the theme's surface and text, no
   background of its own, the temperature large, tabular figures, one
   accent (a yellow dot for now on today's bar), and blue only for a
   chance of rain or snow.
6. **It moves once.** When the card is drawn, each day's bar draws
   from its low end, and the dot settles after it. Nothing loops. CSS
   alone, inside `@media (prefers-reduced-motion:no-preference)`.
7. **The weather's icons are nine more glyphs of the cards' font**
   (Material Symbols, made by `scripts/subset-icons.py`), not emoji
   and not a second font.
8. **One request, a little wider.** The seam asks Open-Meteo for the
   current weather and twelve hours with the days, and checks their
   temperatures' units as it checks the days'; humidity and wind are
   shown only where named in the units expected. The result gains
   `now`; the hours are on the card only.
9. **The card credits the data**: "Weather data by Open-Meteo.com"
   (CC BY 4.0).

## Alternatives considered

- **Painted skies** (the first mockups): a gradient and moving weather
  behind the numbers, about 10 KB of rules. The owner found them too
  heavy and chose the plain card.
- **What was asked, never read again** (the first version of this
  decision): nothing leaves on a view, and the card always agrees with
  the reply above it; but it goes stale within hours. The owner chose
  live.
- **Live with nothing kept**: the place would have to ride in the
  card's address, and a failed draw would show nothing.
- **A card with every forecast** (the first version of this
  decision): no argument, and nothing for a small model to get wrong.
  But a forecast checked along the way, for a walk or a brief, would
  put a card in front of a person who never asked about the weather.
  The owner chose the agent's choice.
- **A separate tool** (`weather.show`): the same choice, but a whole
  tool's words, which the list has no room for, and a second call.
- **The rules in `style.css`**: nothing declared, but past the sheet's
  limit, and paid by every card.
- **Emoji for the weather**: no font work; but drawn differently on
  every device, and not at all in the screenshots' browser.
- **A week on every card**: fuller, like the app that inspired it; but
  the card would then say more than the agent was told. The agent
  asks for up to seven days today.

## Consequences

- A place a person asked the weather of is on the home server for a
  day, under their owner alone, where before nothing was kept.
- A `CardDecl` says whether it draws a forecast; ten declarations say
  no.
- The tool list is 34 bytes from its limit, and `style.css` 230.
- The live service could not be reached where this was written; the
  request's new parameters are from Open-Meteo's documentation, and a
  real install is their check.
- Nothing here depends on Open WebUI but how any card reaches the
  chat: the card is the gateway's own page.
