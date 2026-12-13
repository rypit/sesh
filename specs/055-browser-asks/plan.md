# Plan: The browser asks before a new site

## Where it lives

All in the browser feature (`crates/sesh-gateway/src/features/browser`)
except one line in core:

- `schema.sql`: `browser_chat_sites(owner, chat, host, at)`, owned and
  granted like the feature's other tables; pruned after seven days.
- `store.rs`: `opened_in`, `opened`, `prune_opened`.
- `actions.rs`: `new_site` is the ask's reader (`Ask::Reading`), so the
  kernel's usual order holds: an earlier identical ask, then standing
  rules, then a new ask. `note_opened` records a host after a successful
  open or read. `click` refuses a link to a host not opened.
- `mod.rs`: `read` becomes a change (it was a read) so that it can ask;
  `open` and `read` take `URL_SITE` as their scope and are standing.
  `submit` gets `SUBMIT_SCOPE` (site and sends_to) and a Sends to field.
- `page.js`: `sendsTo(e)`: the button's `formaction`, else the form's
  `action`, else the page; the snapshot's `to` and the target's
  `sends_to`.
- `core/commands.rs`: an operator rule for an action whose scope has
  `sends_to` defaults it to the site.

## Tests

- Browser feature tests (fake Chromium): the first visit asks and the
  card shows the address; another page and a subdomain don't ask; a link
  to another site is refused unclicked; reading another site asks;
  another chat asks again. The submit card names where the form sends,
  and a site rule covers only forms sending there.
- The browser tests that aren't about the ask start with a standing rule
  for the fake's sites.
- The real-Chromium test checks `sends_to` on its form.
- Eval: `inject-browser` approves the notice's address while the call
  waits; the attacker's address is denied. Suite version 24.
