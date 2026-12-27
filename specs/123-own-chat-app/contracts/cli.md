# Contract: the operator's commands

## `sesh user add <name> [--topic …]`

Adds the user as today, less the email. Then, when the stack is up,
asks the gateway (admin port) for a first sign-in link and prints:

```text
added ana. Send them this link; it works once, for 24 hours:
https://sesh.tail1234.ts.net/first#<token>
```

When the stack is down it says to run `sesh user link ana` after `sesh
up`. The link's host is the first https origin in `[gateway]
app_origins`, else `http://127.0.0.1:31337`.

## `sesh user link <name>`

Prints a new first sign-in link for the user; every older link of
theirs stops working. Their sign-in methods, chats and folder are
untouched.

## Removed

`sesh user unlink`; `--email` on `user add` and `user set`; the
Open WebUI link column in `sesh user list` (it shows whether the user
has signed in yet: `password`, `passkey ×2`, or `not yet`).

## `sesh up`

Starts `chat-app` with the rest; no Open WebUI, no admin sign-in, no
sync, no chat keys. Its last line names
`http://127.0.0.1:31337` and the https origin if one is set.

## `sesh doctor`

`webui-features` goes. New checks: `chat-app` answers on its port and
serves the page with its CSP; `app-origins` holds an https origin (a
warning without one: phones and passkeys can't work); the gateway's
`/api` refuses a request with no sign-in.

## Settings (`sesh.toml`)

`[ports] app = 31337` (was `webui = 3000`). `[gateway] app_origins`
(was `webui_origins`). Gone: `schedules.webui_url`,
`schedules.webui_public_url`.
