# Tasks: A link in a reply opens only if sesh saw it

- [ ] T001 Tests first (finding): every form of FR-002 is found, with its span; character references, backslash escapes and tabs in attributes are decoded; ordinary prose finds nothing
- [ ] T002 `core/links/scan.rs`
- [ ] T003 Tests first (ClearURLs): trackers removed, a redirect wrapper unwrapped, an exception kept, a blocked provider marked; every pattern compiles
- [ ] T004 `core/links/clean.rs`, ClearURLs' `data.min.json` and its licence vendored under `core/links/clearurls/`
- [ ] T005 Tests first (checking): a read address passes, one with data added doesn't, a redirector with an unknown target doesn't, the person's own address passes, trailing punctuation is allowed, a bare address becomes `[site](page)`, the reasons are right (FR-003 to FR-006)
- [ ] T006 Tests first (streaming): any split of a reply gives what the whole gives; text without addresses is never held past its word; a 16 KiB word is released stopped (FR-007)
- [ ] T007 `core/links/mod.rs`: the read sets, the check, the stream
- [ ] T008 Tests first (relay, scheduler, tool calls): a link from a tool result passes and an invented one is replaced, streamed and whole; a background run's post is checked; the set is forgotten at the run's end (FR-001, FR-003)
- [ ] T009 Relay, `core/agents/mcp.rs`, `core/runs/`
- [ ] T010 Tests first (card): the page shows the site, the address and the reasons, opens only a web address, audits without the address, refuses another owner and expires (FR-008)
- [ ] T011 `card_grants.link`; `core/cards/link.rs`; `Target::Go`, `Acted::Go`, `card.js`
- [ ] T012 The bad-site list: `bad-sites.txt` written empty by `sesh init` and `sesh up`, mounted read-only, read at start (FR-005, FR-010)
- [ ] T013 `make screenshots`; ADR 0086; AGENTS.md; architecture; principles' component map
