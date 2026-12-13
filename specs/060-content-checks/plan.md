# Plan: Content checks

- `features/google_sheets/actions.rs`: `plain_values` on the values
  paths; `reaches_out` (spaces removed, uppercase, the name followed by
  `(`) on the formulas path.
- `core/cards/model/words.rs`: `hidden` widened; `escape` and
  `escape_value` mark a repeated U+FE0F. The test that every hidden
  character gets its marker checks in pieces under the field limit and
  reads the markers back in order, so it stays fast.
- `features/google_calendar/actions.rs`: `address` is `policy::address`.
