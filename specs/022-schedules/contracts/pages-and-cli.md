# Contract: the person's page, the admin API and the CLI

## The schedules page (approvals listener, `:7002`)

- `GET /schedules/{grant}`: the page. The grant's secret is in the
  address's fragment; the page's script sends it with each request, as
  the approval card does.
- `POST /schedules/{grant}/state`: the owner's schedules, recent tasks
  and notification settings.
- `POST /schedules/{grant}/act`: `{schedule, action}` with `pause`,
  `resume`, `extend`, `cancel`, `loud_on`, `loud_off`, `to_main_chat`.
- `POST /schedules/{grant}/settings`: quiet hours, the daily limit, on
  or off.
- A wrong or expired grant gets the same "this link has expired" for
  every route. Every action is audited as the person's.
- `GET /frame/{grant}`: the small frame the gateway adds to its posts,
  with one button that opens the page.

The approval page and card gain a method's declared choices
(contracts/connector.md); `POST /approve/{id}` and `POST /card/{id}`
accept them only for methods that declare them.

## Admin API (`:7005`)

`GET /admin/schedules?owner=`, `POST /admin/schedules/{pause, resume,
extend, cancel, run}` with `{owner, id}`, `GET /admin/schedules/status`
(for the doctor: paused for failures, runs that never ended, results
waiting to be posted, chat keys refused).

## CLI

```text
sesh schedule list <owner>
sesh schedule pause|resume|extend|cancel|run <owner> <id>
```

`list` prints id, name, trigger, next run, end date, state and the last
run's status; never the request text unless `--full`.

## `sesh doctor`

- `schedules`: schedules paused for failures; runs that started and
  never ended; results waiting more than an hour.
- `webui-chat-keys`: each linked person's key is accepted.
- `webui-features`: the four API-key switches.
- A warning when `[gateway] time_zone` is unset.
