# Plan: Login warning

- `core/cards/login.rs`: `draw` adds `Block::Warn(NEW_SITE)` when
  `Stands::Missing`, and `Block::Warn(OTHER_ALPHABET)` when a label of the
  host starts with `xn--` and the card isn't used. A unit test there.
