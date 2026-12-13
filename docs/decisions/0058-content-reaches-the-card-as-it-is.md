# 0058. Content reaches the card as it is

- **Status**: Proposed
- **Date**: 2026-12-13
- **Feature**: specs/060-content-checks
- **Supersedes / Amends**: none

## Context

The threat model found that a sheet formula can send cells to a web
address when the sheet opens (F18), and that some characters a person
can't see, and look-alike letters in calendar addresses, reached cards
and calls unmarked (F20).

## Decision

1. The sheets values paths refuse text that starts with `=`; the
   formulas path refuses functions that fetch from the web.
2. Cards mark variation selectors, separators, odd spaces, private use
   and the remaining invisible format characters; a lone U+FE0F after
   an emoji stays.
3. Calendar addresses follow the mail address rule (ASCII only).

## Consequences

- The agent can't write a formula that pulls in outside data, even one
  the person wants; it can ask them to add it.
- A value that starts with `=` is refused on the values path; a real
  formula goes through the formulas path, whose card shows each one.
- Private-use icons in text now show as markers.
- Warning on long values and leading `+ - @` stay open (specs/060).
