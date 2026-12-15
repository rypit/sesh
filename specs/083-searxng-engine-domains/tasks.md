# Tasks: SearXNG goes out only to its engines

- [x] T001 Tests first (gateway): `public:<domain>` parsed and matched (the domain and its subdomains, web ports only, no look-alike, no address); another host refused before any lookup (FR-001)
- [x] T002 The proxy's `public:<domain>` rule
- [x] T003 `scripts/searxng-engines.sh` reads each engine's hosts in the pinned image; `engines.txt` rewritten (FR-002)
- [x] T004 Tests first (CLI): the default engines' domains; other engines' domains in `ways-out.yaml`; every listed engine's domains taken by the proxy's parser; an engine with no host refused; `compose.yaml` opens the defaults' domains (FR-003 to FR-005)
- [x] T005 `Searxng::domains`, the check, and `searxng-out`'s command from them; `compose.yaml`
- [x] T006 Strict stack: another public host refused by `searxng-out`, a default engine's host not (FR-006); compiled, and the probe tried against a local proxy
- [x] T007 ADR 0079; the architecture's way-out paragraph
- [ ] T008 `make stack-test STACK_TESTS=strict_stack` (CI)
