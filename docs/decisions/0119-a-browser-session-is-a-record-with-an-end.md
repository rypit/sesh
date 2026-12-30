# 0119. A browser session is a record with an end

- **Status**: Proposed
- **Date**: 2026-12-30
- **Feature**: specs/126-browser-sessions
- **Supersedes / Amends**: amends ADR 0014 d3 and ADR 0077 d2 (a live
  view's grant names its session, where it named only the feature and
  the agent); ADR 0043 d12 (a session is a record the core keeps, and
  the screen seam gains `last`, `close` and `again`); ADR 0050 d6 (the
  small card may show an ended session's site as a checked host name;
  the address is still sent only to the larger window). ADR 0050 d3
  (the browser's one page) and ADR 0111 d8 (an agent's session is one
  run's at a time) stand until spec 127.

## Context

After a test of sesh's own chat app the owner wrote on 2026-12-30: "in
one chat I used the browser a few times, and all the browser cards
seemed to be tied to the active, latest card. I’d like for sessions to
be able to be stopped and restarted, and older sessions should just show
wherever the browser was at the time of competing its browser session."

A live view named nothing but the agent. A browser call's effect
carried the agent's id, the run kept it as its delivery's key, every
opening of a chat made a new grant for "this feature, this agent", and
the grant's stream was the agent's one browser page as it is now. So
every card of every turn, in every chat of that agent, showed the same
picture, and nothing was kept of where the browser was when a piece of
work finished. A session, in ADR 0043 d12, was "something a feature
opens that outlives a call": it had no end.

Asked how several sessions should run at once, the owner chose "Tabs,
as a second PR": a page for each chat and each background run in the
agent's one browser is spec 127. This decision is the session, its
card, stopping and starting again, with the browser still at one page.

## Decision

1. **A session is a row the core keeps.** `sessions` (owner-scoped,
   forced row-level security) holds one row for each use of an agent's
   session by one run: its id, owner, agent, feature, run and chat,
   whether it is `live` or `ended`, and once ended when, why, the site,
   the address and whether a picture is kept. Only
   `core/sessions/life.rs` reads or writes it and holds its words
   (`a_states_words_live_in_its_module`). The core names no feature:
   the feature's id is data in the row (R2, R3).
2. **Everything a live view names is the session.** `cx.session()`'s
   `wait` finds or starts the calling run's session where it already
   took the session for the run; `opened` returns
   `Effect::OpenSession(SessionRef(<session id>))`; the delivery's key
   is that id; the card grant's `about` is `<feature>/<session id>`;
   `live_of` reads the row under the grant's owner. A grant can show
   only its own session, however often a chat is opened (R1, R7).
3. **One function ends a session**, `Kernel::session_end`, under the
   page's turn and by a compare-and-set, so two endings make one. It is
   called by a core job that looks at the live sessions in memory every
   two seconds and reads their runs (a run's session ends when its run
   is no longer running, however it ended), by the next work to take
   the page, by the person's "Stop", by a live socket whose screen has
   no page (`lost`), and at the gateway's start (`restarted`). No call
   is added to the ways a run ends (R4).
4. **At the end the core asks the screen for the page as it is**
   (`Screen::last`: a picture taken now, and the place), and keeps the
   picture on the gateway's volume through `core/blobs.rs` (a core
   folder, the owner's folder, the session's id), the place's host as
   the site if it is a valid host name, and the place as the address
   to start again from. The picture is kept only as bounded JPEG bytes
   (1 MiB) and never read by the gateway; at most 200 a person (R5,
   R6).
5. **The card is drawn from the row.** Live, it is the live view as it
   was, with "Stop". Ended, it is the kept picture's frame, one line of
   fixed words with a time and a checked host name, and "Start again".
   The kept picture reaches the card over the socket the card already
   opens, as one binary message before `{"type":"ended"}`; no route
   serves a picture and no card's HTML holds a `src`. A live card
   becomes the ended one by itself: the end is broadcast to the
   session's open sockets (R7).
6. **"Stop" is the person's**, on the card and in the larger window:
   its audit row is written first and it is not made without it; the
   session ends as `stopped`, control is handed back, and the screen is
   told to put the page away (`Screen::close`). The agent's calls in
   that same run are then refused in the core's words; a later run
   starts a new session (R8).
7. **"Start again" is the person's**, on an ended card with a kept
   address: an audited step (`Audit::step`) that makes the same row
   `live` as the person's own. Where the page is still as the session
   left it nothing is loaded; otherwise the screen opens the kept
   address as an address the person typed (`Screen::again`: the
   feature's own check, then the egress port). No run holds such a
   session: it ends when the person stops it, when no card or window
   of it has been open for `[gateway.browser] unwatched_secs` (600),
   or when the agent next takes the page. While it is live the egress
   port counts what it reaches and names no host, as in a takeover
   (R9, R10).
8. **A session's row and picture go with its card**: when its chat is
   deleted and when its run is pruned; a picture also when it is past
   the person's 200 (R6).

## Threat model

New household data in the gateway's store: a picture of a web page as
the agent's browser last showed it, and that page's address, kept after
the work that made them. Either can show what the person is signed in
to.

- **Who may read them**: the owner, on their own card, opened by a
  grant bound to them, and nobody else: the row is under the owner's
  policy, the picture in the owner's folder of the blob store, and the
  card's routes refuse another person as every card's do (negative
  tests, SC-008). The operator's backup holds them, as it holds every
  sent file.
- **An agent never gets them**: no result, notice or tool carries a
  picture, a site or an address; the agent is told only, in fixed
  words, that its owner stopped a session.
- **The address is never shown or recorded**: not on a card, in an
  audit row, in a log line. The card shows the site, and only as a
  host name the card model checked. It is used once more only when the
  person presses "Start again", and then passes the same checks as an
  address they type in a takeover (ADR 0050 d5).
- **What a page can do with it**: a page chooses its own picture and
  address, so both are outside content. The picture is bounded bytes
  shown as an image in a sandboxed card whose policy allows images
  only from the card's own stream; the address is bounded, must be
  `http:` or `https:`, and is never text on a card.
- **When they go**: with the chat, with the run after thirty days, and
  the oldest pictures past 200 a person.
- **"Start again" loosens nothing**: it opens no page's sends and
  marks no site as the person's; a site they then drive on in a
  takeover is theirs as before (ADR 0056).

## Consequences

- A chat's browser cards each show their own session, and an old one
  shows where it ended, on any device.
- The gateway's volume and backups grow by up to 200 pictures a person.
- The `Screen` seam has three more calls, each with a default.
- An install made before this change is made again (ADR 0043 d30): the
  table joins schema step 1.
- Until spec 127 an agent's browser still has one page: a second piece
  of work waits for it, and a chat finds the page where the last work
  left it.

## Alternatives considered

- **Derive a session from the run** (the run's id as the card's key):
  can't tell the person's own session from the agent's, nor hold two
  sessions of one run.
- **One session a chat**, its one card re-attached by later turns: not
  what the owner described, and a chat's history would lose where each
  turn ended.
- **A call into sessions from every way a run ends**: five places
  through three functions, one inside an action's open transaction
  that can't await a screen.
- **Serve the picture on a route, or inline in the card's state**: a
  new framed route and a wider image policy for one card, or a megabyte
  of base64 on every draw.
- **Keep the picture in the person's folder**: its git history would
  keep every picture after the chat is deleted.
- **`Input::Go` for "Start again"**: it opens the page's sends as the
  person's input does and marks the site as one they drove on.
