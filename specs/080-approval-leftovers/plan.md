# Plan: What is left of the approvals' threat model

## Constitution Check

- I: authority stays in the gateway; a window's word no longer decides
  control. Strengthened.
- IV: a confirmation, like an ask, is answered only from its owner's
  signed-in chat; the model list wants Open WebUI's signed header.
  Strengthened.
- V: a service's confirmation is a side effect's yes: it now waits for
  the same signed-in yes as an ask. Strengthened.
- II, III, VI, VII, VIII, IX: no change. No new dependency.
- X: each rule has a test (below).

## Changes

- `core/answers.rs`: an offered answer is an ask's or a confirmation's;
  `offer_confirm`; `answer_in_chat` answers either.
- `core/cards/confirm.rs`: `confirm_act` checks the confirmation still
  waits and returns the chat's words (`Acted::Chat`).
- `core/tables.rs`: `card_grants` gains `control` and `opened_by`.
- `core/cards/mod.rs`: grants carry those two; `Opened::control`;
  `opens` presses capped by `OPENS_MAX`; `Acted::Control`.
- `core/sessions.rs`: `LIVE_MAX_SECS`; `live_of` caps the slide;
  `live_open` issues a control grant; `live_socket` takes control from
  the grant, once.
- `core/cards/routes.rs`: `/act` answers a control grant's window as
  `control.address`.
- `core/cards/live_view.js`, `live_control.html`: "Open" asks the
  gateway for the window's grant; the window sends only its secret.
- `core/relay/mod.rs`: `USER_JWT_MAX_SECS`, `USER_JWT_SKEW_SECS`;
  `verify_user` wants `iat`; `models` wants a verified header.
- Stack tests: a confirmation answered through the admin port's chat;
  the stack's signed header carries `iat`.

## Tests

- `core/confirm/tests.rs`: a press alone decides nothing; another
  person's chat is refused; the owner's chat decides.
- `core/sessions/tests.rs`: the slide stops at its cap; the small view's
  grant can't take over whatever it says; "Open" issues a control grant
  good for one window, which a control grant can't do.
- `core/cards/tests.rs`: an `opens` button mints at most `OPENS_MAX`.
- `core/relay/tests.rs`: `iat` required and bounded; the model list
  refuses a missing or bad header and answers a good one.
