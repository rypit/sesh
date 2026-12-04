# Quickstart: validating cards from one model

## Unit and checks

```sh
make check
cargo test -p sesh-gateway pages::        # every_frame_in_the_chat_is_a_card, each card's tests
cargo test -p sesh-gateway card::          # the model: Words/Outside, the escape, the renderer
cargo test -p sesh-stub-llm                # the stub's show steps answer briefly
```

Expect: every framed prefix passes the extended check (contracts/card-page.md);
the escape marks every hidden character in the fixture; a `Card` with
outside text never renders a link, script or event attribute.

## Stack tests, one at a time

```sh
make images IMAGES="gateway stub"
make stack-test STACK_TESTS=memory_stack
make stack-test STACK_TESTS=schedule_stack
make stack-test STACK_TESTS=browser_stack
make stack-test STACK_TESTS=secrets_stack       # Google card decline audited first
make stack-test STACK_TESTS=google_docs_stack   # calendar.show, mail.draft and the draft card
make stack-test STACK_TESTS=hardening_stack     # custom.css mounted; /theme.css served
```

Expect: a show call's result carries the summary; the draft card's
Send sends once and writes the approved `mail.send` row first; a
changed draft is refused.

## Card screenshots

```sh
make screenshots          # writes docs/screenshots/cards/<connector>/*.png
make screenshots-check    # what CI runs: regenerate, fail on any difference
```

Expect: every file in contracts/screenshots.md, nothing else; a second
run changes nothing.

## In Open WebUI (screenshots)

1. `STUB_SCRIPT=agent sesh up` on a stub stack with a user and an agent
   with `memory,schedule,browser,mail,calendar`.
2. In the chat: `[agent:show-memories]`, `[agent:show-schedules]`,
   `[agent:show-logins]`, `[agent:show-calendar]`, `[agent:draft]`,
   plus the approval, login, Google, task and live view steps.
3. Screenshot each card with Open WebUI set to light and to dark, on a
   light system (Chromium `prefers-color-scheme: light`), at 1280 and
   358 pixels wide. Expect: dark cards when Open WebUI is dark,
   whatever the system; Open WebUI's greys, font and 28-pixel buttons.
4. Put `:root{--app-bg:#0b1d33;--app-fg:#e8f0ff}` style overrides in
   the operator's `custom.css`, restart Open WebUI, reload: the cards
   take the same colours as Open WebUI.

## Doctor

`sesh doctor` → `webui-features` passes, naming the theme variables it
found and that `custom.css` holds the colour-scheme rule.
