# Plan: Approvals and access

## Constitution check

- Trusted-plane code stays Rust; the card script only hands the words to
  Open WebUI. No `unsafe`.
- The gateway derives every scope from the owner: the answer's owner is
  the relay's verified account; ask limits count by owner.
- No secret in a file, log or fixture: the answer code, the status key
  and the consent cookie live in memory and are compared by hash or
  HMAC. The stub authority's values are fixed test values.
- Built as if fresh: the asks table loses `secret_sha256`, with no
  migration.
- One new dependency, approved: `psl` (the public-suffix list, built in).

## Changes

- F6: `core/answers.rs` (offer and answer in chat); `core/cards/ask.rs`,
  `cards/routes.rs`, `model/card.js` (a press gives the words;
  `input:prompt:submit` to Open WebUI); `core/relay/mod.rs` (answers
  decided before any run, stripped from history); `core/kernel` (no
  secret; `answer(id, by)` checks the owner); `core/notify.rs` (chat
  link); `core/commands.rs` (test stack's `/admin/test/asks|answer`);
  stack and eval harnesses.
- F21: `core/policy.rs` (`widenable` by `psl`; `DEFAULT_RULE_SECS`);
  the ask card's rule note.
- F28: `core/index` (granted kinds), `features/docs/client.rs` (tags by
  owner), `sesh-core` (reserved `sesh`).
- F29: `core/asks.rs` (counts by owner), `core/notify.rs` (one ask rings
  per quiet hours).
- F31: `core/grants.rs` (cookie binder), `cards/routes.rs`,
  the stub authority.
- F32: `core/agents/status.rs` (token, no name), `core/audit.rs` (name
  hash), `deploy/searxng/settings.yml` (rendered from `[searxng]
  engines` by `up/compose.rs`), `config.rs` (the setting and its check),
  `deploy/searxng/engines.txt` and `scripts/searxng-engines.sh`.
