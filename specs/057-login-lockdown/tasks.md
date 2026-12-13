# Tasks: Login lockdown

- [x] T001 Tests first: subdomain, form sending elsewhere, not a plain sign-in, failed first login
- [x] T002 `on_site` exact; ledger L-SEC-011 and G-073
- [x] T003 `loginFields`: fields in the password's form; `action`; `plain`
- [x] T004 `login`: refuse elsewhere; fill only when not plain; approve only on success
- [x] T005 ADR 0055
- [ ] T006 F3 (which sites may get a login card), once the person decides
- [ ] T007 `make stack-test` (the fake bank's sign-in is plain and sends to itself)
