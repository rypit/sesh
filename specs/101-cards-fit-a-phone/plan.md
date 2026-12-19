# Plan: Every card fits one phone screen

**Spec**: `specs/101-cards-fit-a-phone/spec.md`

## Where

- `core/cards/model/style.css`: facts beside their labels (`dl.fields`
  a two-column grid, `.in` rows), a decision's buttons side by side,
  tighter spacing, `.quote.long`, `.track`, `.list` and `.scroll`
  boxes, none on `html.page`.
- `core/cards/model/render.rs`: `short` (a fact beside its label: plain
  text of up to 48 characters a line, a time, a file, a site, a
  schedule); the expiry on the top line (`card`), not under the
  buttons; a long quote's box `quote long`; `Block::Scroll`; a track of
  more than four steps (`LONG_STEPS`) says so above a `track long` box.
- `core/cards/model/card.js`: a long track scrolls to its first step
  not done, or to its end.
- `core/cards/model/mod.rs`: `Block::Scroll`, `PHONE_HEIGHT`, the test.
- `core/cards/model/words.rs`: `Line::text`, to measure a line.
- `core/cards/model/forecast.css`, `route.css`: tighter rows; a
  route's steps in a box.
- `core/cards/connect.rs`: making the client folded; a shorter note,
  and shorter still under a warning; `WONT_FIT` in fewer words.
- `core/seams/oauth.rs`: "the address below" (it is in the fold).
- `features/job/`: the recipe's name beside its label, the save folded,
  the notes in fewer words.
- `features/memory/cards.rs`: the facts in a `Block::Scroll`.
- `features/google_mail/mod.rs`: the send note in fewer words.

## Not changed

No component boundary, scope, approval rule or threat-model mitigation
changes: no ADR. specs/071's long-quote thresholds are unchanged.
