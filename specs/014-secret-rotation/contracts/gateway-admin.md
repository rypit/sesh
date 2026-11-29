# Contract: the gateway's new admin routes

All three routes sit on the admin listener (`:7002`, loopback and Tailscale), behind `Authorization: Bearer <SESH_GATEWAY_ADMIN_TOKEN>`, as the other `/admin/*` routes are. None of them echoes a value.

## `GET /admin/secret-store`

- **What it does:** forces a fresh universal-auth login with the gateway's client id and secret, then looks up a probe name that is never set, so the project membership is checked too. It reads no value and returns none.
- **200:** `{"ok": true}`, or `{"ok": false, "reason": "<why, at most 120 characters>"}`.
- **Audit:** none. This is an operator health check, and touches no credential.

## `POST /admin/paperless/admin-password`

- **Body:** `{"password": "<new>"}`, 24 to 128 characters of `[A-Za-z0-9_-]`. Every value sesh generates (`random_token`, 43 base64url characters) meets this.
- **What it does:** through `connectors/docs.rs`, signs in to Paperless with the gateway's current admin login, then sets the admin user's password.
- **200:** `{"ok": true}`.
- **Refusals:** 502 `{"ok": false, "reason": …}` when Paperless refuses; 400 when the value is out of range.
- **Audit:** an `admin` row with the outcome, and no value.

## `POST /admin/feeds/admin-password`

The same contract as above, for Miniflux, through `connectors/feeds.rs`.

After either change, the CLI saves the value and recreates the gateway, so its next sign-in uses the new one.
