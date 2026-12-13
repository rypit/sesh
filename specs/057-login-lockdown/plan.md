# Plan: Login lockdown

- `sites.rs`: `on_site` is exact; its tests move subdomains to the
  "doesn't match" list (L-SEC-011, G-073 updated).
- `page.js`: `loginFields` scopes the code and user to the password's
  form; adds `action` and `plain`.
- `actions.rs`: `login` refuses a form that sends elsewhere, fills but
  doesn't send a form that isn't plain, and approves only on success.
- Tests (fake Chromium): a subdomain and a form sending elsewhere fill
  nothing; a confirm-with-password form is filled, not sent; a failed
  first login asks again.
