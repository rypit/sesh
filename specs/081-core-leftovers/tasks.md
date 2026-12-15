# Tasks: The core's leftovers from the threat model

- [x] T001 Tests first: Teredo addresses refused, other 2001:: kept
- [x] T002 `outside_home` refuses 2001:0000::/32
- [x] T003 Tests first: `proxy::parse` takes `--own`; `ways-out.yaml` gives each proxy the own addresses
- [x] T004 `proxy::parse` takes them and `proxy::run` sets them before it listens; `ways_out::overlay` writes the three proxies' commands
- [x] T005 Tests first: two same-named pending uploads, neither given away; one left, given to its owner
- [x] T006 `find_unassigned` gives an owner only to the one match
- [x] T007 Tests first: the run's header on a background run and a chat; a call naming an ended run refused; a call naming its run lands there; the runtime sends `_meta`
- [x] T008 Runtimes and the relay send `x-sesh-run`; `direct` and `execute` take the named run; the runtime passes it on each call
- [x] T009 ADR 0078 and its README row; contracts/runtime.md
- [ ] T010 `make stack-test` (CI; not run here)
