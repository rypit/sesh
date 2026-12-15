# Tasks: The threat model's leftovers in mail, the doctor and the stack tests

- [x] T001 Tests first (feature): plain drafts bounded an hour; an asked draft not counted; another owner's apart (F16)
- [x] T002 `google_mail`: the `google_mail_drafts` table, the `drafts_per_hour` setting, the bound in the check and the handler
- [x] T003 Tests first (doctor): `time-machine` with a fake `tmutil` (excluded, included, none) (F14)
- [x] T004 The `TimeMachine` seam (`host/time_machine.rs`) and the `time-machine` check
- [x] T005 Tests first (doctor): `own-addresses` (empty with a browser, news or schedule agent; set; no such agent) (F25)
- [x] T006 The `own-addresses` check
- [x] T007 Strict stack: an outside name resolves from no internal-only container (F26); compiled, not run here
- [ ] T008 `make stack-test STACK_TESTS=strict_stack` (CI; not run here: Docker is shared)
