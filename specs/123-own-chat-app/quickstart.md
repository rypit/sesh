# Quickstart: check sesh's own chat app

Prerequisites: a checkout on this branch, Docker, `make images`
(`IMAGES="gateway stub"` is enough for the stub path).

## 1. Fresh stack, no Open WebUI

```sh
sesh setup --stub
sesh up
docker compose ls; docker ps --format '{{.Names}}'
```

Expected: no `open-webui`, `webui-port`, `redis-openwebui` container; a
`chat-app` container; `sesh up`'s last line names
`http://127.0.0.1:31337`. `sesh doctor` passes.

## 2. First sign-in (User Story 2)

```sh
sesh user add ana
```

Open the printed link on the host: set a password; the chat opens.
Open the link again: "This link no longer works". `sesh user link ana`
prints a new one; the first stays dead.

## 3. Chat, stop, thinking (User Stories 1 and 7)

Sign in as ana at `http://127.0.0.1:31337`. Send a message: the typing
bubble, then the stub's reply streams. With `STUB_SCRIPT=agent` and a
script that sends thinking: the thinking line counts, opens, then
closes to "Thought for Ns". Press stop mid-reply: the reply ends where
it was and is in `chats/` in ana's folder.

## 4. Card answered with one press (User Story 3)

Ask the stub agent for something that asks (the stack's `testgate`
feature). Press the card's approve button: it counts at once. Copy the
card frame's address into a private window and press: nothing is
decided.

## 5. Phone over https (clarification Q2)

```sh
tailscale serve --bg --https=443 http://127.0.0.1:31337
tailscale serve --bg --https=7002 http://127.0.0.1:7002
```

Set `[gateway] app_origins = ["https://<name>.ts.net"]` and
`approvals_base_url = "https://<name>.ts.net:7002"`; `sesh up`. On the
phone: open the https address, sign in, make a passkey in Account, add
to Home Screen; sign out; sign in with the passkey.

## 6. Times and swipe (User Story 8)

Set the computer's time zone to Europe/Lisbon, reload: every time on
the page and its cards reads in Lisbon time. Drag a chat left on the
phone (or swipe sideways on the trackpad): each message's time shows.

## 7. Automated

```sh
make check                        # includes node --test app/test
make stack-test STACK_TESTS=household_stack
make stack-test STACK_TESTS=strict_stack
```
