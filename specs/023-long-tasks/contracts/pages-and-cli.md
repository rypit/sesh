# Contract: pages and commands

## The person's page (approvals listener, same grant as specs/022)

- `POST /schedules/{grant}/state` also returns Activity: tasks and
  scheduled runs, newest first, each with title, agent, status line,
  times and steps (escaped).
- `POST /schedules/{grant}/act` gains, with `{task, action}`:
  `cancel_task`, `delete_task` (an ended task's record).
- `GET /task-login/{grant}/{task}`: the card under the message of a
  task that waits for a login. No content.
- `act` with `{task, action: "login_form"}` → `{url}`: a one-time login
  form for the site that task waits on. 409 if the task isn't waiting
  for a login; 404 if it isn't the grant owner's.
- A task waiting for an approval says where to decide; one waiting for
  a login has an "Add the login" button.

Every bad grant gets the one answer it gets today.

## The result in the chat

```
**<title>** · background task · <status line>

<the agent's reply, plain>
```

The status line is one of: "Finished, nothing was changed";
"Prepared: <change> waits for you"; "Submitted: <change>";
"Confirmed: <change>"; "Stopped: <reason>", followed by what was and
wasn't changed.

## Notifications (content-free)

- "Your agent finished a task"
- "Your agent needs you" (an approval or a login a task waits on)
- "A task stopped"

## Admin API (admin listener only) and CLI

- `GET /admin/tasks?owner=` → `sesh task list <owner> [--full]`
- `POST /admin/tasks/cancel` → `sesh task cancel <owner> <id>`
- `GET /admin/tasks/status` → `sesh doctor`'s `tasks` check: running
  past the piece limit, past their deadline, results waiting over an
  hour.
