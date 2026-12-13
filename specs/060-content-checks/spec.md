# Spec: Content checks on sheets, cards and guests

- **Feature**: 060-content-checks
- **Date**: 2026-12-13
- **Threat model**: findings F18 and F20 (cards group, the parts that need no decision)
- **Decision**: ADR 0058

## Why

- **F18.** A sheet formula such as `IMPORTXML`, `IMAGE` or `IMPORTDATA`
  fetches a web address when the sheet opens, so a formula the agent
  writes can send cells out. Nobody has checked whether the values path
  parses a leading `=` as a formula.
- **F20.** The hidden-character check missed variation selectors, the
  line and paragraph separators, spaces of other widths, private-use
  characters and some format characters, all of which can carry data a
  person doesn't see on the card. Calendar guest addresses took
  look-alike letters.

## What changes

1. The values paths (`update_values`, `append`) refuse a value whose text
   starts with `=` after leading spaces.
2. The formulas path refuses a formula that calls `IMPORTXML`,
   `IMPORTHTML`, `IMPORTDATA`, `IMPORTFEED`, `IMPORTRANGE` or `IMAGE`.
3. Cards mark, as `⟦U+XXXX⟧`, the characters above. The emoji variation
   selector (U+FE0F) stays as it is after anything but itself, so emoji
   still read; a run of them is marked from the second on.
4. Calendar guest and calendar addresses go through `policy::address`,
   the rule mail uses: ASCII only.

## Requirements

- FR-001 No value that starts with `=` is written on the values path.
- FR-002 No formula reaching the web is written.
- FR-003 Every hidden character, and every repeated U+FE0F, shows as its
  marker on a card and never raw in a value kept for editing.
- FR-004 A calendar address with a non-ASCII letter is refused.

## Left for later

- Warning on long values that scroll (F20): a card layout change.
- Leading `+`, `-` and `@` on the values path: refused only once a real
  account shows they're parsed, since a value like `-5` is common.
