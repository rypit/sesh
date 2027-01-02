# Quickstart: proving each session has its own card, and ends

Prerequisites: `make test-db`. For the pictures, Docker (`make
screenshots`); for the real browser, `make images IMAGES=browser`.

## 1. The checks (no stack)

```sh
cargo test -p sesh-gateway-core sessions::
cargo test -p sesh-feature-browser session
cargo test -p sesh-features the_live_view
cargo test -p sesh-cli --test principles a_states_words_live_in_its_module
make app-test
```

The first holds the card's own tests: two runs' cards show two
sessions (SC-001, SC-003), a card ends within the tender's look
(SC-002), a stop refuses the agent's next call (SC-004), a session
started again ends unwatched (SC-006), another owner is refused the
card, the picture and the window (SC-008).

## 2. By hand (stub stack: `sesh setup --stub`)

1. In one chat, ask the agent to open two different sites in two
   turns. After each turn its card stops being live by itself and
   shows the page and "Ended … on <site>". The first card doesn't
   change when the second turn runs.
2. Reload the chat, and open it on a second device: both cards show
   the same pictures.
3. In a third turn, press **Stop** while the agent works: the card
   shows "You stopped it …", and the agent says its owner stopped the
   browser.
4. Press **Start again** on the first card: it is live on the first
   site. **Open**, **Take over**, give back, close the window. Leave
   it: after ten minutes (or `[gateway.browser] unwatched_secs`) it
   shows "Ended …".
5. `sesh audit --owner <you> --feature browser` shows `live.stop`,
   `live.again` and `live.end` rows, none with an address.

## 3. The real browser

```sh
make stack-test STACK_TESTS=browser_chrome_stack
```

proves, against Chromium, that the last picture is taken at the end
with nobody watching, that a stopped session's page is blank, and that
starting again opens the kept address through the egress port.
