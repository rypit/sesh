# Tasks: Calendar cards mark invitees who aren't contacts

- [x] T001 Tests first (contacts): the core learns which addresses are contacts, case aside; another contact's search result doesn't count; an agent without contacts, or a person who hasn't connected them, gets no answer; nothing is written (FR-002, FR-003)
- [x] T002 `core/known.rs`: `Knows`, `Kernel::known`, `Cx::known`; `Feature::knows` on every declaration
- [x] T003 `google_contacts` answers
- [x] T004 Tests first (calendar): with a feature that keeps contacts, add and change cards mark the invitee who isn't one and not the one who is; only invitees are asked; without it, invitees are shown and nobody marked (FR-004 to FR-006)
- [x] T005 Calendar's `about_add` and `about_change`; the add sample shows the row; `ABOUT_MAX` 5 (FR-007)
- [x] T006 `make screenshots`
- [x] T007 ADR 0084; AGENTS.md; contracts/core.md
