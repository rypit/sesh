# Tasks: A page goes only where the person let the agent go

- [x] T001 Tests first (core): `Screen::handed_back` on each way of handing back
- [x] T002 `Screen::handed_back`; the browser ends the person's window for sends
- [x] T003 Tests first (fake Chromium): redirects, refreshes and scripts stopped and named; `open`'s own site let through
- [x] T004 Browser: the page's sites, the stop in `on_request`, `stopped` in each reply
- [x] T005 Tests first (fake Chromium): windows caught before they load; a read's redirect stopped
- [x] T006 Browser: auto-attach for windows; `read_fresh` stops and re-checks
- [x] T007 Tests first (fake Chromium): a frame's and a service worker's sends held
- [x] T008 Browser: `Fetch` on every attached frame and worker; `Held` by session
- [x] T009 Real-Chromium checks in `browser_chrome` (written; run by CI)
- [x] T010 ADR 0072 and its README row
- [ ] T011 `make stack-test` with the real browser image (CI; not run here: Docker is shared)
