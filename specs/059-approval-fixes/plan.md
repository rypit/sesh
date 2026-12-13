# Plan: Approval fixes

- `core/kernel/mod.rs`: `rule_from_answer` only checks and returns an
  `AnswerRule`; `rule_in` inserts and audits a rule in the caller's
  transaction (`save_rule` uses it too); `answer_path` saves the rule
  after the compare-and-set. `run_stored` runs `change.check`. `gate`
  holds on the winning ask when the insert hits the unique index.
- `core/tables.rs`: `asks_one_pending`.
- `core/testing/probe.rs`: `send`'s check refuses while a "sends stopped"
  item exists, so a test can change what the check finds.
