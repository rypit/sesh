# Plan: Google setup is said where the person is

**Spec**: [spec.md](spec.md) | **Research**: [research.md](research.md)
| **Contract**: [contracts/connect-card.md](contracts/connect-card.md)
| **Decision**: ADR 0092

## Summary

The authority a grant is at declares how a client is made there, and a
feature what it needs turned on. The core's connect card draws that in
each of its three states and opens the authority's pages by buttons
whose press the core answers. The pages a person comes back to, and a
refused call's words, say what to fix. Rust only, in the gateway; one
line of the card's script; no table, no new dependency.

## Constitution check

- **II (no route but the gateway)**: the gateway reaches none of the
  new addresses; the person's browser opens them on a press.
- **III (no secret to an agent)**: nothing typed is echoed; no new
  word, address or audit row holds a value (FR-013).
- **VI (outside text is never instructions)**: the authority's `error`
  is matched against a closed set and never shown; the install's
  address is drawn as outside text.
- **VII (local-first)**: no new service is reached.
- **VIII (one module a component)**: the console's host joins the
  OAuth seam's markers in the component map; the service ids stay in
  the modules that hold their hosts.
- ADR: yes (0092). It amends ADR 0045 d7 (who makes the client) and
  the card model's "an outside address opens only from the link card".

## Changes

- `core/declare.rs`: `Setup`, `Fault`, `Redirects`; `Authority::setup`;
  `Grant::services`. `declare::check` refuses a grant whose services
  aren't plain ids.
- `core/seams/oauth.rs`: `GOOGLE_SETUP` (the words and the three
  addresses), `takes_redirect`, `turn_on_address`; `Failed::Client`
  and `Failed::Redirect` from the token endpoint's `error`.
- `core/seams/google_drive.rs`, each Google feature's `client.rs`:
  `SERVICES`; each `mod.rs` names them in its grant.
- `core/cards/model`: `Target::Beside` (`data-out=beside`), drawn by
  `render.rs`, opened by `card.js`'s `out(address, beside)`.
- `core/cards/connect.rs`: `View` (service, setup, redirect address,
  whether it fits, whether there is anything to turn on); `draw` for
  the three states; the verbs `make`, `clients` and `turn_on`,
  audited like the others and answered with `Acted::Out`.
- `core/grants.rs`: `grant_back` takes the authority's `error`;
  `Back::Not` carries `Words`; `grant_take` says which of three a
  refused token request was; `grant_refused` adds where the fix is
  told to a 401 or 403.
- `core/cards/routes.rs`: `/grant/back` passes `error` on.
- `core/mcp_out.rs`, `core/rest_out.rs`: use `grant_refused`.
- `core/commands.rs`: the card route's `says`; `sesh-cli`'s
  `commands::card` prints it.
- `core/testing/linked.rs`: the test authority declares a setup, the
  other one none; the fake authority refuses a secret.
- `core/cards/mod.rs`: the connect card's fixtures (five states).
- `crates/sesh-cli/tests/principles.rs`: the marker.
- Documents: FR-014.

## Tests (first)

- `oauth`: which redirect addresses Google takes; the setup's
  addresses are https on the console's host; the turn-on address;
  the token endpoint's errors.
- `grants`: the card with a setup in each state (steps, address,
  buttons, their answers and audit rows); the warning; no setup, no
  change; `error=access_denied`; a refused secret; an undeclared
  error leaves no trace; a 403's words.
- `render`: `Target::Beside`; the frame check still passes.
- `features`: every feature with a grant at Google names services.
- Conformance and the hostile walk: untouched, with the address
  hostile in the connect card's fixtures.
- `make screenshots`.

Stack tests are unchanged: the stub's authority is moved by
`[outside]`, so its redirect rule isn't applied, and the card's
existing verbs are as they were.
