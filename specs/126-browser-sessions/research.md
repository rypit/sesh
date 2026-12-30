# Research: Each browser session has its own card, and ends

Each decision answers one question the spec left to the plan. The code
cited is main at 4e95c9b; `core/` is `crates/sesh-gateway-core/src/`,
`features/browser/` is `crates/features/browser/src/`.

## R1. Why every card follows the newest one

- **Finding**: a live view names nothing but the agent. The browser's
  calls return `Effect::OpenSession(SessionRef(<agent id>))`
  (`core/sessions.rs`, `SessionHandle::opened`); the run keeps it as a
  delivery whose key is the agent's id (`core/effects.rs`); and each
  time a chat is opened every run's deliveries are addressed afresh
  (`core/relay/chats.rs`, `cards_of`), where the session's arm of
  `Kernel::card_address` calls `live_link(owner, agent, feature)` and
  drops the key. The grant it makes has `about = <feature id>`
  (`card_grants`), and `live_of` turns that into "the session container
  of this agent", whose screen is the browser's one page
  (`features/browser/cdp.rs`, `HUB`, by the container's address). So
  each card of each turn, in every chat of that agent, is a new grant
  onto the same page as it is now.
- **Finding**: nothing ends. `Live.used` remembers which run last used
  the session and is read against the stored runs; no row, picture or
  place is kept when a run ends, and the card's own "Live view ended"
  is only its socket closing.
- **Decision**: the fix is a session with an id of its own, kept by the
  core, that every one of these steps names: the effect, the delivery's
  key, the grant's `about` and the socket.

## R2. What a session is in the core

- **Decision**: a row of a new core table, `sessions` (data-model.md),
  with a random 32-hex id. It is started in `SessionHandle::wait`, the
  call every driving action already makes "before it drives the
  session": when the calling run doesn't hold the page's live session,
  the page's earlier session (if any) is ended first (R4) and a new one
  is started for the run. `SessionHandle::opened` returns
  `Effect::OpenSession(SessionRef(<session id>))` for the calling run's
  live session. `Live.used` (feature, agent → run) becomes
  `Live.current` (feature, agent → the live session: its id, its run or
  "the person's", its watchers), and stays in memory, as control does;
  the stored row is the truth of what ended and what was kept.
- **Rationale**: `wait` is already the one place a run takes the
  session, under the rule "the run that last used it keeps it while it
  is in progress" (ADR 0111 d8). A session id in `SessionRef` flows
  unchanged into the delivery's key (one card a session; a run that
  gets a second session after the first was lost gets a second card),
  and the type's own doc already says "its id, never a secret".
- **Alternatives**: deriving a session from the run alone (run id as
  the key) can't tell a session the person started again from the
  agent's, and can't hold two sessions of one run; a session per chat
  (one card that later turns re-attach to) is not what the owner
  described ("used the browser a few times", each card completing).
- **A session's transitions take the page's turn**: starting and ending
  both capture or change the page, so they run one at a time for each
  (feature, agent), under an async lock in `Live`. With spec 127 the
  key gains the page.

## R3. Where a session's rows are written, and its state's words

- **Decision**: `core/sessions/life.rs`, a child of `core/sessions.rs`,
  is the one module that reads and writes `sessions` and holds its
  state's words (`live`, `ended`) and its reasons (`finished`,
  `stopped`, `unwatched`, `restarted`, `lost`). A row for it goes in
  `STATES` of `crates/sesh-cli/tests/principles.rs`
  (`a_states_words_live_in_its_module`), and the table in
  `core/tables.rs` (step 1, `owner_tables`, its rights, the module's
  list), with a `_zone` beside each time (ADR 0118). Session rows are
  written in a transaction of their own (`Kernel::in_tx`), never the
  calling action's, so a refused action doesn't unmake a session whose
  card is already promised.
- **Rationale**: ADR 0107 d1 (a state's words live in its module); the
  core names no feature, so the table is the core's and names the
  feature by the declaration's id as data.
- **Built as if fresh** (ADR 0043 d30): the table joins schema step 1.
  An install made before this change is made again, as with every
  recent spec that added to step 1.

## R4. When a session ends, and who notices

- **Decision**: one function, `Kernel::session_end(id, why)`, ends a
  session, whoever asks: it takes the page's turn, checks the session
  is still the live one (so two endings make one), hands control back
  if the person had it, asks the screen for the page as it is now
  (R5), closes the page when `why` is `stopped`, saves the picture,
  writes the row (`ended`, when, why, site, address, whether a picture
  was kept), wakes the session's windows (R7) and writes its audit
  row. It is called from:
  1. **the tender**, a core job (`start_core_jobs`, every 2 seconds)
     that looks only at the live sessions in memory: a run's session
     whose run is no longer running ends as `finished`; the person's
     session nobody has watched for `unwatched_secs` (600) ends as
     `unwatched`. With no live session it reads nothing;
  2. **`SessionHandle::wait`**, when another run (or the same chat's
     next turn) takes the page before the tender looked: the earlier
     session is ended first, so its picture is of the page before the
     new work moves it;
  3. **the person's "Stop"** (R8) and **"Start again"** on another
     card (R9);
  4. **the live socket**, when the screen says the session's container
     has no page any more: `lost`;
  5. **the gateway's start** (`Kernel::recover`): every row still
     `live` is ended as `restarted`, across owners, with no picture.
- **Rationale**: a run is ended from five places through three
  functions in `core/runs/ending.rs`, none of which holds the kernel's
  screens, and one of them inside an action's open transaction
  (`cancel_of`). Reading the stored run, as `session_wait` already
  does, needs no new hook and can't miss a way a run ends. Two seconds
  is the floor the repository already gives a guard that looks again
  (specs/117 FR-023) and keeps SC-002's three seconds.
- **Alternatives**: a `run_ended` call into sessions from every ending
  (five call sites, one of which can't await a screen); capturing only
  when the card is next drawn (the page may have moved by then, and
  SC-002 fails).
- **A change approved after its turn ended** (`Kernel::stored` runs an
  ask's stored call "in the run that asked, whatever has become of
  it"): its run is over, so `wait` starts no session for it. It takes
  the page (ending the person's session there, if one is live), its
  live-view effect is already dropped today (`Added::Gone`), and the
  follow-up run the answer queues gets a session and a card of its own.

## R5. What the screen is asked at the end

- **Decision**: the `Screen` seam (`core/sessions.rs`) gains three
  calls, each with a default so a feature that keeps nothing still
  conforms:
  - `last(at) -> Option<Last>`: the page as it is now, `Last { picture:
    Option<Vec<u8>>, place: Option<String> }`. The browser takes a
    fresh screenshot (`Page.captureScreenshot`, JPEG, the live view's
    size and quality) and never the cached frame: frames only flow
    while someone watches, so the cache can be minutes old.
  - `close(at)`: the page is put away. The browser ends what the page
    may send, and loads its blank page; the headed browser keeps its
    one page (ADR 0050 d3).
  - `again(at, address) -> Result<(), Words>`: the person asks for this
    address again. The browser checks it as an address the person
    typed in a takeover (`sites::typed`, then the egress port), lets
    the page's main frame go to that address's own site for this one
    load, and opens it; it opens no sends and notes no person's site,
    because the person typed nothing. Refused in the feature's words.
- **Picture bound**: the core keeps a picture only if it is at most
  `PICTURE_MAX` (1 MiB) and starts with a JPEG's first bytes; anything
  else is "no picture". It is never decoded, resized or read by the
  gateway.
- **Rationale**: ADR 0043 d12 (what runs in a session is the
  feature's; the core names none) and ADR 0050 d4 (the feature refuses
  in its own words). `Input::Go` was considered for "Start again" and
  rejected: it opens the page's sends as the person's input does and
  marks the site as one the person drove on, neither of which a
  reload of the agent's own page should do.

## R6. Where the picture, the site and the address are kept

- **Decision**: the picture's bytes go on the gateway's volume through
  `core/blobs.rs`, in a core folder `sessions` (`Blobs::under`), under
  the owner's folder, named by the session's id; the row says only
  that one is kept (`picture boolean`). The site is the place's host,
  kept only if it passes `Host::new` (the card model's checked host
  name). The address is the place, bounded (`ADDRESS_MAX`, 2048) and
  only `http:` or `https:`, kept in the row for "Start again" alone:
  no card, audit row, log line, notice or result ever carries it
  (FR-004; ADR 0050 d7).
- **Limits and removal**: after a picture is saved, a person's
  pictures past `PICTURES_MAX` (200) are dropped, oldest first (the
  row keeps its facts, `picture = false`). A session's row and picture
  go when its chat is deleted (`core/chats`, `delete`) and when its
  run is pruned (`Kernel::prune_runs`, 30 days: the run's deliveries,
  and so its card, go then too); a missing blob reads as "no picture"
  (a backup copies the database and the volume at two moments).
- **Rationale**: `core/sent.rs` is the precedent (bytes first, then the
  row; the row's delete, then the blob). Features may not name the
  file system (`a_persons_folder_is_named_in_one_place`), and no core
  table holds `bytea`.
- **Alternatives**: the person's git folder beside the chat (a JPEG a
  turn in a repository that is their memory, and its history would
  keep every picture after the chat is deleted); `bytea` in the row
  (every list of sessions would carry megabytes unless every query is
  careful).

## R7. How the card shows a session, live and ended

- **Decision**: still the core's one live card, `/c/core/live/<grant>`,
  and still the one card with a script of its own. The grant's `about`
  becomes `<feature id>/<session id>` (the column's pattern allows it;
  `login_link` already uses `<feature>/<host>`), and `live_of` reads
  the session's row under the grant's owner, so a grant can only ever
  show its own session. The card is drawn from the row:
  - **live**: as today, with "Stop" beside "Open"
    (contracts/session-card.md);
  - **ended**: the heading, the picture's frame (`Block::Live`), one
    `Block::State` line from fixed words with typed slots (a time and
    a checked host), and "Start again" where R9 allows it. No outside
    text reaches a label or a button.
- **The picture reaches the card over the socket it already has**: an
  ended session's socket sends the kept JPEG as one binary message,
  then `{"type":"ended"}`, and closes. The card's script shows a binary
  message as a blob in `#live`, as it does a live frame. No route
  serves a picture, no `src` is written into a card's HTML
  (`render::check` still refuses it) and the shell's policy stays
  `img-src blob:`.
- **A live card turns into the ended one by itself**: `session_end`
  sends on a broadcast in `Live`; each socket of that session answers
  with the kept picture and `{"type":"ended"}`. The script then asks
  for the card again (`/state`), which now draws the ended card, and
  puts the picture it holds back into the new frame. Pages that
  weren't open draw the ended card when the chat is next opened.
  Nothing has to find which grants a session has (each chat open mints
  new ones) and no `/api/events` event is needed.
- **Script changes** (`core/cards/live_view.js`, still one
  `ws.send(`): a message `ended`; the socket's close no longer writes
  "Live view ended" over an ended card; a picture kept in the script is
  put back whenever the card is drawn again (the card script replaces
  `#card` whole); a click on the picture opens the larger window only
  while the card has an "Open" button. The larger window
  (`live_control.html`) says "This session has ended" on `ended` and
  stops taking input.
- **Alternatives**: a route that serves the JPEG (a new framed route
  and a wider image policy for one card); base64 in the card's state
  (a megabyte in a JSON string on every draw, and `data:` in the
  policy); `Event::card` to reload frames (needs every grant id a
  session ever got).

## R8. "Stop"

- **Decision**: a button on the live card and in the larger window,
  `Target::Post { path: "act" }`, verb `stop`, one press. `act_on_card`
  passes it to `Kernel::live_stop`: the audit row is written first
  (`live.stop`, the person's; a stop can't fail once begun, so it
  isn't made without its row: ADR 0107 d4), then `session_end(id,
  stopped)`, which hands control back, takes the last picture, closes
  the page and ends the row. The answer redraws the card as ended. A
  press on a session already ended changes nothing and draws the ended
  card.
- **The agent**: `SessionHandle::wait`, about to start a session for a
  run, first asks `life` whether that run has a session ended as
  `stopped`; if so the call is refused with the core's words "Your
  owner stopped this browser session; they can start it again from its
  card." (`Refusal::Conflict`), for the rest of that run. Read from
  the row, so it holds for a job's later calls in the same run. When
  the person starts that session again the row is `live`, then ended
  for another reason, and the refusal is gone.
- **In the larger window**: the socket takes `{"type":"stop"}` from a
  control grant only, as it takes `take` and `give`.

## R9. "Start again"

- **Decision**: a button on an ended card that has a kept address and
  whose agent is still the owner's, verb `again`. `Kernel::live_again`
  takes the page's turn and:
  1. refuses with "Your agent's browser is in use right now." (409)
     when the page's live session is a run's and that run is running,
     or the person is in control of it;
  2. ends the person's other session there, if one is live;
  3. through `Audit::step` (`live.again`, the person's; it can fail):
     if this session was the last on the page and the page wasn't
     closed since, nothing is loaded; otherwise `screen.again(at,
     address)`, whose refusal is the card's message;
  4. makes the row `live` again as the person's, and the memory's
     current session this one;
  5. answers `Acted::Open` with a new grant for the same session (from
     the pressed grant, `grant_from`), so the frame loads the card
     afresh with a new socket.
- **Whose it is**: the person's (FR-015): no run holds it, so the
  agent's next `wait` on that page ends it and starts its own. While
  it is live the egress port counts what the page reaches and names no
  host, as in a takeover (`Live::driven` is true for it).
- **"As the session left it"**: `Live` keeps, for each page, the id of
  the last session that used it and whether it was closed since; a
  gateway restart forgets it, and then the address is opened.

## R10. Settings

- **Decision**: one operator setting, `[gateway.browser]
  unwatched_secs` (default 600, 60 to 86400), beside the other live
  view times (`live_ttl_secs`, `takeover_max_secs`), mapped to
  `Settings::session_unwatched`. `PICTURES_MAX` and `PICTURE_MAX` are
  constants: nobody has asked to change them.

## R11. What the gallery, the pictures and the checks need

- The live view's fixtures (`sessions::fixtures`) gain the ended
  card's states, each with a card of its own: ended with a picture
  (`over`), ended by the person (`over-stopped`), ended with no
  picture and no site (`over-bare`). The stream's own states stay
  (`waiting`, `taken-over`, `closed`, `ended`), and the live card
  gains "Stop". `docs/screenshots/cards/browser/live*` are drawn again
  (`make screenshots`, Docker); `every_card_fits_one_phone_screen`
  reads them. CI's `card-screenshots` job is filtered by path and
  doesn't list `core/src/sessions.rs` or `core/src/sessions/`, where
  the live card is drawn: the filter gains both.
- Budgets that hold: `live.css` under 1024 bytes and `style.css` under
  13 KB (no new rule is needed: the ended card uses blocks the style
  already draws); one script in the shell; `STREAM_JS` with one
  `ws.send(` and no `textContent`.
- Tests that pin today's shape and change with it:
  `the_live_view_is_a_card_with_its_stream_opened_by_its_own_grant`
  (`about`, the delivery's key), `an_agents_session_is_one_runs_at_a_time`,
  `the_live_view_is_drawn_still_in_each_state_a_person_sees`, the
  browser's `the_agent_drives_its_browser_and_the_person_sees_it_live`.

## R12. What must be decided on record

- **ADR 0119**, written in its task: a session is a record with an
  end; the core keeps an ended session's last picture, site and
  address for its owner (new outside content in the gateway's store:
  the threat model's entry); the small card may show an ended
  session's site as a checked host name (amends ADR 0050 d6, which
  sent the place only to the larger window; the address still goes
  nowhere but there); the live grant names its session (amends ADR
  0014 d3 and ADR 0077 d2); the screen seam's three new calls (amends
  ADR 0043 d12's contract §7a); the person can stop a session and
  start it again; several at once are spec 127 (ADR 0050 d3 and ADR
  0111 d8 stand until then).

## R13. Left for spec 127, and what this leaves ready for it

- A page for each chat and each background run: `Live`'s keys and the
  screen's `at` gain the page; ADR 0050 d3 (one page) and ADR 0111 d8
  (one run at a time) are amended there. Nothing kept by this spec
  names "the agent's browser": the row, the card, the grant and the
  socket name the session (FR-021).
- Not proven here: that a headed Chromium on the container's one
  display paints several tabs' pictures at once. It is spec 127's
  first research question, and needs the real browser image.
