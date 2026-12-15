# Tasks: What is left of the approvals' threat model

- [x] T001 Spec, plan and ADR 0077 with its README row
- [x] T002 Tests first: a confirmation's press decides nothing; the owner's signed-in chat does (confirm tests)
- [x] T003 Confirmations answered in the chat; the stack tests answer them there
- [x] T004 Tests first: the live grant's slide stops at its cap; only a control grant takes over, once (sessions tests)
- [x] T005 `LIVE_MAX_SECS`, control grants, the window's script
- [ ] T006 Tests first: one grant opens at most `OPENS_MAX` cards (cards tests)
- [ ] T007 `opened_by` and the cap
- [ ] T008 Tests first: the signed header wants a bounded `iat`; the model list wants it (relay tests)
- [ ] T009 `verify_user`'s bounds and the model list's check; the stack's header carries `iat`
- [ ] T010 Architecture notes; fmt, clippy and the gateway's tests
- [ ] T011 Stack tests (CI; not run here)
