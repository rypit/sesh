# Specification Quality Checklist: Fixes from the architectural reviews

- [x] No implementation details beyond the names the owner and the code already use
- [x] Focused on what the person sees and what the gateway tells them
- [x] Every requirement testable, each with an acceptance scenario (US1 to US4)
- [x] Success criteria measurable (SC-001 more than ten calls; SC-002 a failing-first test per scenario; SC-003 every check)
- [x] Edge cases named
- [x] Scope bounded: the reviews' other fixes are out of scope, each its own spec
- [x] Every open question answered under Clarifications, each choice marked as the owner's to change
- [x] No principle weakened: approvals, scoping and audit are unchanged for every call (constitution I, II, V); a script in a job still passes the gate and the kernel
- [x] An ADR records what touches the gateway's rules (ADR 0099)
- [x] FR-006's Dependabot change has no test of its own: it is configuration, and its effect is the test on the switch list's version
