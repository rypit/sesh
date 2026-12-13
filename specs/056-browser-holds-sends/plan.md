# Plan: Hold what a page sends

- `cdp.rs`: `Fetch.enable` adds a Request-stage pattern for every
  request. `on_request` lets a fetch go, and a send only while `Sends.open`
  covers its host; otherwise it is kept in `Sends.held`. `open_sends`,
  `close_sends`, `held_sends` (marks them told), `release_sends(host)`,
  `drop_told_sends`. A paused event with response fields still goes to
  `on_response` (downloads).
- `actions.rs`: `page()` drops told sends first; `page_keeping()` for
  `browser.send`. `finish` reports `held_sends`. `submit` and `login`
  open sends to their host. `check_send` and `send`. `click_on` refuses a
  covered target.
- `mod.rs`: the `send` action (always asks, standing, scope site and
  sends_to); the takeover's `input` opens sends for `PERSON_SENDS`.
- `page.js`: `target` hit-tests with `elementFromPoint`.

## Tests

- Fake Chromium: a script button's GET goes on, its POST and PUT are
  held and listed; `browser.send` to a host with nothing held is refused
  unasked; the card names where; yes lets only that host's go; the next
  call fails the rest; a covered element isn't clicked.
- Real Chromium (`browser_chrome`, run by `make stack-test`): a script's
  POST is held and reaches the site only when let go; a button under an
  overlay is covered.
