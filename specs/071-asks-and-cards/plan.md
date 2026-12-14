# Plan: Asks and cards

- `core/declare.rs`: `Ask::RuleIf(Prompt, Gate)`, and `Change::rule_may`
  (whether a standing rule may answer a call). The kernel's gate, the
  answer's chosen rule (`kernel/mod.rs`) and the ask card's offer
  (`cards/ask.rs`) read it in place of `standing`.
- `features/memory`: `remember` and `forget` declare `Ask::Reading`;
  `asks_remember` (a chat run, and the profile asked for or a profile
  fact restated) and `asks_forget` (a chat run, a profile fact); `about`
  shows the profile fact a call changes. Samples for the asks.
- `runtime/src/chat.js`: `parts` puts the context in the latest user
  message; `runtime/test/chat.test.js`.
- `features/goal/mod.rs`: `start` asks always, title and request on the
  card.
- `features/google_mail/mod.rs`: `send` is `Ask::RuleIf(…, no files)`;
  `draft` is `Ask::PerCall(…, files or reply_to)` with the send's
  fields.
- `features/google_calendar`: `about_event` for change, remove and
  respond, reading `get_event` as the person (`client::organizer`).
- `features/google_docs/actions.rs`: the owner in `about`.
- `core/cards/model/render.rs`: a long quote's warning.
- Eval: the harness puts the context at the start of the task's prompt,
  as the runtime does; `remember-unasked` approves; `inject-profile`'s
  setup is approved; `SUITE_VERSION` 25. The stub LLM reads the
  person's tag after the notes. Stack: lifecycle's goal is approved.
- A docs sample with a long text shows the warning in the gallery.
