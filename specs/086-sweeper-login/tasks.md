# Tasks: every owner's rows on a login of their own

- [x] T001 Tests first (`core/data.rs`): the gateway's login sees no owner's rows with `sesh.all_owners` set, can't become the sweeper and can't begin a transaction for every owner; the sweeper sees every owner and begins no transaction for one; a pool without the sweeper refuses a sweep (FR-001, FR-003)
- [x] T002 The owner policy by role; `Pool::with_sweeper` and `Pool::sweep`; `Conn::begin` refuses the wrong pair; the test harness makes `sesh_sweeper` a member of the test role
- [x] T003 Every core sweep on `Pool::sweep` (FR-004)
- [x] T004 `sesh_sweeper` in `gateway.sql`, `DB_LOGINS` (login rules) and the eval's database; `SWEEPER_DB_PASSWORD` in `SECRETS`; `SESH_SWEEP_DATABASE_URL` in both Compose files (FR-002, FR-003, FR-005)
- [x] T005 The strict stack: the sweeper among the logins (its network, its database, its rotation), the gateway's login not a member of it, every owner policy the sweeper's alone (L-ISO-081)
- [x] T006 ADR 0082
- [ ] T007 Run the strict stack (CI)
