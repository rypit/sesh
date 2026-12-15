# Tasks: What the browser left open after specs/072 and specs/074

- [x] T001 Tests first (fake Chromium): a read's page that sends on load, its frame and its worker
- [x] T002 Browser: `read_fresh` pauses every request, attaches its frames and workers, fails sends, frames elsewhere and long addresses
- [x] T003 Tests first (fake Chromium): a long address failed and named; one in the person's window let go; a GET with a body held
- [x] T004 Browser: `REQUEST_URL_MAX` in `on_request`; a body is a send; `long_requests` in each reply
- [x] T005 Tests first: the egress port closes a socket when its gate says; the browser closes each kind of socket with its window
- [x] T006 Core: `Until` from `Gate::socket` and `Screen::send`; the port selects on it. Browser: sockets kept by what opened them, closed by `close_sends`, `close_person_sends` and `drop_told_sends`
- [x] T007 Tests first (fake Chromium): a tab whose page is never told is closed, not let go
- [x] T008 Browser: `on_target` closes such a tab after `WINDOW_WAIT`
- [x] T009 Real-Chromium check in `browser_chrome` for FR-001 (written; run by CI). FR-005 has none: a real Chromium can't be made to leave a tab's page untold
- [ ] T010 `make stack-test` with the real browser image (CI; not run here: Docker is shared)
