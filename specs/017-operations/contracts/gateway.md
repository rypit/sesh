# Contract: gateway

## Listeners

| Listener | Port | Binds | Serves |
|---|---|---|---|
| approvals (`SESH_APPROVALS_LISTEN`) | 7002 | loopback and the gateway's `gateway-edge` address | approval pages, cards, forms, Google consent, the live view, `/health` |
| **admin (`SESH_ADMIN_LISTEN`, new)** | 7005 | loopback and the gateway's `gateway-edge` address | `/admin/*` (every route that was on 7002), `/admin/version` |

- **Agent tokens:** refused on both, as today.
- **Any `/admin` path on 7002** answers 404.
- **Compose** publishes `127.0.0.1:${SESH_ADMIN_PORT:-7005}:7005`.

## `GET /admin/version` (admin token)

`{"version": "0.1.0", "schema": 1}`

## `sesh-gateway --version`

Prints `sesh-gateway 0.1.0 schema 1` and exits. `sesh up` runs it from the image before starting the gateway.

## The schema check at start

- **When the gateway starts:** with a Postgres audit URL, it reads `SELECT max(version) FROM schema_version`. A version higher than its own `SCHEMA_VERSION` makes it exit, logging `stored schema N is newer than this gateway (schema M)`.
- **Missing table, or no rows:** accepted, for a stack from before 017 that `sesh up` is about to record.
