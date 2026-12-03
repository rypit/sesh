# Implementation Plan: Credential cards in the chat

**Feature**: specs/033-credential-cards · **ADR**: 0039 · **Date**: 2026-12-03

## Summary

A call refused for a missing secret in the owner's chat turn makes the
gateway note a card; the relay adds it to the reply. A website login
is typed in the card; Google is connected from a card that opens
Google's page in a new tab; a key the install shares is the
operator's.

## Where things live

| What | Where |
|---|---|
| The cards (login, a task's login, Google) and their words | `crates/sesh-gateway/src/pages/credential_card.rs` |
| The one handler that stores a form's value, audit first | `pages/approve.rs` (`fill`) |
| A turn's noted cards, at most three | `relay/turns.rs` (`wants_card`, `note_card`, `take_cards`) |
| Adding them to a reply | `relay.rs` |
| A missing or refused website login | `browser/mod.rs` (`missing_login`, `login`) |
| A missing Google connection | `connectors/google.rs` (`need`) |
| What a consent link is now | `google.rs` (`consent`, `set_up`) |
| A task's form for its card | `pages/my_schedules.rs` (`login_card` action) |
| Who may frame a card | `pages/mod.rs` (`framed_page`) |

## Constitution check

- II, VI: no agent text on a card but a validated host name; an agent
  can't put up a card or learn its address.
- Secrets: only the gateway writes the store; nothing typed is echoed,
  logged or audited. The audit row comes first.
- VIII: no new component and no new module reaching one.
- X: each rule has a test, the negative ones included.

Schema 10 adds `site_logins` (which sites have a stored login, never a
login), so a person's card can list and forget them. A card itself is
a `credential_forms` row, an in-memory consent link or a page grant.

## Tests

Unit: `pages::credential_card::tests`, `connectors::google::tests`,
`task::tests::a_task_waits_for_a_login_and_resumes_once_it_is_stored`,
`pages::tests` (who may frame). Stack: `task_stack` (the card in a
chat turn, and a task's card saved in the card).
