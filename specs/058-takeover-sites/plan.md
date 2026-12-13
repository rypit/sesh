# Plan: Takeover sites

- `cdp.rs`: `Page` keeps `person_sites`: the host at each of the person's
  inputs, and each place the page moves to while their input lets it send.
- `schema.sql`, `store.rs`: `browser_person_sites (owner, agent, host, at)`.
- `actions.rs`: `page()` keeps the page's person sites in the rows and
  refuses on one; `open` uses `open_asks` (F2 or F10) and clears the
  related person sites when it opens; `check_send` and `send` refuse too.
- `mod.rs`: `OPEN_SITE` prompt for `browser.open`.
- `live_control.html`: the hint.
- Tests on the fake Chromium: refused after a takeover, asks again in the
  same chat, cleared by yes, still held in a later run.
