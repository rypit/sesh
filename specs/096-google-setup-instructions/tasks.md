# Tasks: Google setup is said where the person is

- [x] T001 Tests first (`oauth`): which redirect addresses Google takes, a moved authority takes any; the setup's addresses; the turn-on address; `invalid_client` and `redirect_uri_mismatch` from the token endpoint (FR-001, FR-007, FR-009)
- [x] T002 `core/declare.rs`: `Setup`, `Fault`, `Redirects`, `Authority::setup`, `Grant::services`; `core/seams/oauth.rs`: `GOOGLE_SETUP`, `takes_redirect`, `turn_on_address`, `Failed::Client`, `Failed::Redirect`
- [x] T003 Each Google feature names what it needs turned on, beside its host; a test that every one does (FR-002)
- [x] T004 Tests first (`render`): `Target::Beside`; then the target, its drawing and `card.js` (FR-006)
- [x] T005 Tests first (`grants`): the connect card with a setup in each state, its buttons' answers and audit rows, the warning, and a card with no setup unchanged (FR-003 to FR-007)
- [x] T006 `core/cards/connect.rs`: `View`, the three states, the verbs `make`, `clients`, `turn_on`; the fixtures
- [x] T007 Tests first (`grants`): `error=access_denied`, an undeclared error, a refused secret, a refused code; then `grant_back`, `grant_take`, `/grant/back` (FR-008, FR-009)
- [x] T008 Tests first: a 401 and a 403 with a setup and without; then `grant_refused` in `mcp_out` and `rest_out` (FR-010)
- [x] T009 The card route's `says` and `sesh card`'s third line (FR-011)
- [x] T010 The component map's marker (FR-012)
- [x] T011 `make screenshots`
- [x] T012 ADR 0092 and its index row; `AGENTS.md`; the README's Google section; `contracts/core.md`; the `create-feature` skill (FR-014)
- [x] T013 `make check` (cargo-deny by CI: no dependency changed)
- [ ] T014 A person, once, with a real Google account: follow the card from no client to a calendar read, and say where the words or Google's pages differ (not done in this change)
