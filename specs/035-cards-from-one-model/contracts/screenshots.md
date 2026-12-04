# Contract: card screenshots

## Fixtures

`card::fixtures::all() -> Vec<Fixture>`; a `Fixture` is
`{connector: &'static str, card: &'static str, state: Option<&'static str>, card: Card}`
built from fixed mock data and `fixtures::NOW` (2026-01-15 09:00 UTC).
The hostile fixtures (`fixtures::hostile()`) are for the frame check
only and are never screenshotted.

## Files

`docs/screenshots/cards/<connector>/<card>[-<state>]-<desktop|mobile>-<light|dark>.png`

| Connector folder | Cards |
|---|---|
| `memory/` | `note`, `memory-card` (states: `profile`, `empty`) |
| `schedule/` | `schedules-card` (`running`, `paused`, `task-waiting`), `approval-propose` |
| `browser/` | `logins-card` (`empty`), `site-login` (`saved`), `task-login`, `live` (`waiting`), `approval-submit` |
| `calendar/` | `agenda` (`empty`), `approval-create` |
| `mail/` | `draft` (`sent`, `changed`), `approval-send` |
| `feeds/` | `approval-add` |
| `google/` | `google-card` (`not-set-up`, `started`) |

Widths: `desktop` 720, `mobile` 358 CSS pixels; scale 2. Schemes:
`light`, `dark` (`prefers-color-scheme`). The folder holds exactly
these files.

## Commands

- `make screenshots`: regenerate (needs Docker; pulls the pinned image
  once).
- `make screenshots-check`: regenerate and fail on a difference (CI).

## CI job `card-screenshots`

Runs on pull requests and pushes that touch
`crates/sesh-gateway/src/pages/**`, `crates/sesh-gateway/examples/card-gallery.rs`,
`scripts/card-gallery/**`, `docs/screenshots/cards/**` or the
`Makefile`; `permissions: contents: read`; uploads the regenerated
folder as the artifact `card-screenshots` on failure.
