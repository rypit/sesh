# sesh cards: inventory (read-only research, 2026-12-03)

All paths under crates/sesh-gateway/src/. "Framed" = listed in
`pages::FRAMED_CARDS` / `FRAMED_TREES` (pages/mod.rs:155-169) and checked by
`every_frame_in_the_chat_is_a_card` (pages/mod.rs:2306).

## 1. The cards

| # | Card | Route(s) (GET shell + POSTs) | File | Shell built by | Content built by | Grant / proof | LOC (approx, excl. tests) |
|---|------|------------------------------|------|----------------|------------------|---------------|-----|
| 1 | Approval card | GET `/card/{id}`; POST `/card/{id}` (decide), `/card/{id}/state` | pages/approve.rs:712-851 (+ `approval_body` 46-146, `standing_html` 148-207, approvals/render.rs ~330) | **own** HTML + **own** CSP headers (not `card::page`), `#card` is the content box, no `#body` | Rust `format!` fragment, returned as `{state, html}`, `innerHTML` into `#card`; polls every 3 s while pending/running | `gw.cards.check(id, secret, live_ttl)` (card bound to agent + webui user), secret in fragment, sent in body | ~140 card + ~160 body + ~330 render |
| 2 | Memory note | GET `/note/{grant}?added&updated&forgotten&by` | pages/my_memories.rs:130-163 | `card::page` (fully server-rendered) | Rust, counts + display name from the query (shown, never trusted; control chars stripped, 64 chars, `escape`) | none needed to show; button does `location.replace('/memory-card/'+hash)` | ~35 |
| 3 | Memory card | GET `/memory-card/{grant}`; POST `/memory-card/{grant}/state`, `/act` | pages/my_memories.rs:238-581 (shared with the `/memories/` page) | **own** HTML (copies the shell, uses `my_schedules::headers`) | Rust fragment in `{html, facts, profile, message}` -> `innerHTML` into `#list` | `Page::Memories` grant, 1 h (`CARD_SECS`) | ~350 (shared w/ page); PAGE_JS ~50 |
| 4 | Schedules & tasks card | GET `/schedules-card/{grant}` and legacy `/frame/{grant}` (`?s=`/`?t=` focus); POST `/schedules-card/{grant}/state`, `/act`, `/settings` | pages/schedules_card.rs (413) + helpers in pages/my_schedules.rs (`schedule_actions`, `task_actions`, `settings_html`, `activity`, `task_steps`, `owner_of` ...) | `card::shell` | Rust fragment `{html}` -> `innerHTML` into `#body`; re-opens `details[data-k]` after redraw | `Page::Schedules` grant, 30 d | ~330 + shared ~400 |
| 5 | Your logins | GET `/logins-card/{grant}`; POST `/state`, `/act` (forget, replace, disconnect) | pages/logins_card.rs (254) | `card::shell` | Rust fragment `{html, message}`; `replace` answers `{card, secret}` and JS navigates the frame to `/credential-card/...` | `Page::Logins` grant, 1 h | ~250 |
| 6 | Site login card | GET `/credential-card/{id}`; POST `/credential-card/{id}` (save), `/state`, `/decline`, `/forget` | pages/credential_card.rs:74-130, 149-404, 506-537 | `card::shell` + `FORM_STYLE` | Rust `body()` fragment `{state, kind, site, html}`; JS `card()` wires save/no/forget/cancel | one-time form secret (sha256 compare), 15 min (`CARD_SECS=900`) | ~400 |
| 7 | Task login card | GET `/task-login/{grant}/{task}` | credential_card.rs:135-147 (TASK_JS) | `card::shell` | JS asks `/schedules-card/{grant}/act` `login_card` -> gets `{card, secret}` -> runs card 6's JS against it; Cancel posts `cancel_task` | schedules grant, then the form's secret | ~20 |
| 8 | Google card | GET `/google-card/{id}`; POST `/state`, `/decline` | credential_card.rs:414-503, 540-560 | `card::shell` | Rust fragment `{state, kind, html}`; polls every 4 s while open/started | consent link id + secret (`gw.google.consent`) | ~120 |
| 9 | Live browser view | GET `/live/{id}` (+ `/live/{id}/control` window, not framed-card; `/live/{id}/ws`) | browser/live_view.html (65), browser/live.rs:81-112 | static HTML file, `/*card*/` replaced by `card::STYLE` | client-only: WebSocket, JSON status messages + binary JPEG frames into `<img>` via blob URL; all text via `textContent` | `gw.live` grant, secret sent as first WS message | 65 html + ~40 rs |

## 2. Building blocks used per card

Legend: Y = used.

| Block | approval | note | memory | schedules | logins | site login | task login | google | live |
|-------|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| `.who` label | Y | Y | Y | Y | Y | Y | (via 6) | Y | Y |
| `h1` heading | Y (fixed question) | - | Y | Y (schedule name/task title = untrusted, `dir=auto`) | Y | Y (with site host) | Y | Y | Y (agent name via textContent) |
| `h2` section heading | - | - | Y | Y | - | - | - | - | - |
| `.note` line | Y | - | Y | Y | Y | Y | Y | Y | Y (status dot) |
| Summary/headline (`p.head`) | Y (render::summary_html) | - | - | - | - | - | - | - | - |
| Key/value list (`dl.fields`) | Y (render::fields_html, hidden-char markers) | - | - | - | - | - | - | - | - |
| Untrusted text box (`.req`, pre-wrap) | (dd .value) | - | Y (fact) | Y (request) | - | - | - | - | - |
| Warning (`p.warn`) | Y | - | - | - | - | - | - | - | - |
| List rows (`.item` / `section`) with per-row actions | - | - | Y (`section`) | Y (`.item`) | Y (`.item`) | - | - | - | - |
| Row action buttons (`data-act`, `data-id`) | (`data-decision`) | - | Y | Y | Y (`data-site`) | - | - | - | - |
| Two-tap danger confirm | - | - | Y (in-button text swap, 5 s revert) | Y (`.sp`/`.sure` + question, `data-ask`/`data-keep`) | Y (`.sp`/`.sure`, `data-act=ask/keep`) | Y (forget: text swap, no revert) | - | - | - |
| Inline editor (toggle view/edit, textarea) | - | - | Y | - | - | - | - | - | - |
| `details` collapsibles | Y (standing rules; "Exactly what...", `open` when flagged) | - | Y (History) | Y (Details, Activity, Notifications; open state kept by `data-k`) | - | Y (Two-factor) | - | - | - |
| Ordered list (steps) | - | - | Y (`ul` history) | Y (`ol` steps) | - | - | - | - | - |
| Form inputs | radio (standing scope, agents, expiry), checkbox/radio (`data-choice`) | - | textarea | time, number, checkbox (settings) | - | text, password x2 | - | - | - |
| Main/alt buttons row (`.row`) + `.exp` expiry | Y | Y (one button) | Y | Y | - | Y | Y | Y | Y |
| `#result` line (`say`) | Y ("Working...") | hidden when empty | Y | Y | Y | Y | Y | Y | (status span instead) |
| `<time data-at>` localised in JS | - | - | Y (dateStyle+timeStyle) | - (server words) | Y (date only) | - | - | - | - |
| Code block | - | - | - | - | - | - | - | Y (`sesh credential request ...`) | - |
| Image / canvas | - | - | - | - | - | - | - | - | Y (`<img>` blob) |
| Polling | Y 3 s | - | - | - | - | - | - | Y 4 s | WS push |
| Navigate frame to another card | - | Y (-> memory card) | - | Y (-> task login) | Y (-> credential card) | - | - | - | window.open control (popup) |

## 3. Actions (POST endpoints) and their handlers

| Card | Endpoint | Body | Handler | Audit-before-change |
|------|----------|------|---------|---------------------|
| approval | `/card/{id}` | `{secret, decision: approve/deny/always_allow/always_deny, choices?, scope?, agents?, expires?}` | `approve::card_decide` -> `save_rule`, `decide_request` (shared with `/approve/{id}`) | yes (decide_request / save_rule) |
| memory | `/memory-card/{g}/act` | `{secret, action: forget/edit/profile_on/profile_off, fact, text?}` (`forget_all` refused on the card) | `my_memories::memories_act` (shared with page) | yes, id only, never text |
| schedules | `/schedules-card/{g}/act` | `{secret, schedule, task, action}` (pause/resume/extend/cancel/run..., cancel_task, delete_task, login_card) | `my_schedules::schedules_person_act` (shared with page) | yes (page handler) |
| schedules | `/schedules-card/{g}/settings` | `{secret, quiet_from, quiet_to, daily_max, results_on}` | `my_schedules::schedules_settings` | yes |
| logins | `/logins-card/{g}/act` | `{secret, action: forget/replace/disconnect, site}` | `logins_card::logins_card_act` -> `forget_login`, `credential_card::replace_form`, google disconnect | yes (forget, disconnect); replace makes a form |
| site login | `/credential-card/{id}` | `{secret, task, username, password, totp}` | `credential_card_save` -> `approve::fill` | yes (fill), never a value |
| site login | `/credential-card/{id}/decline` | `{secret}` | `credential_card_decline` | yes, checked |
| site login | `/credential-card/{id}/forget` | `{secret}` | `credential_card_forget` -> `logins_card::forget_login` | yes |
| task login | `/schedules-card/{g}/act` `login_card` / `cancel_task` | | schedules handler | yes |
| google | `/google-card/{id}/decline` | `{secret}` | `google_card_decline` | **NO: `gw.google.decline()` runs first and the audit result is ignored** (credential_card.rs:540-560). AGENTS.md says every declining action is audited first. |
| live | WS `/live/{id}/ws` input events | `{secret}` then input | `browser::live::handle_input` | audits takeover (live.rs `audit`) |

Every `/state` endpoint takes `{secret, ...}` and returns the same JSON shape
pattern: `{html, message?, state?, kind?}` or an error `{message}` via `msg()`.

## 4. Duplicated code

JS:
- `post`/`tell`/`say`: `card::BASE_JS` has them, but the approval card
  (`CARD_JS`) and memory card (`PAGE_JS`) each re-implement `post` and
  `tell` (they don't use `card::page`); live view has its own `height()`.
  3 copies of the frame-height `postMessage`.
- "load `/state`, set `innerHTML`, `say(message)`, wire buttons, `tell()`":
  6 copies (approval, memory, schedules, logins, site login, google), each
  slightly different in error handling.
- Two-tap confirm: 4 implementations (memory: label swap + 5 s revert;
  credential forget: label swap, className overwrite, no revert; schedules
  and logins: `.sp`/`.sure` show/hide with a question, but with different
  attribute names, `data-ask`/`data-keep` vs `data-act=ask/keep`).
- "disable every button while posting": 4 copies.
- Polling with a "changed?" check: approval (state) and google (html).
- `time[data-at]` localisation: 2 copies with different formats.
- Navigate the frame to another card keeping the fragment: 3 copies.

Rust:
- `owner_of(grant, secret, Page)` with its expiry message: 3 copies
  (my_memories, logins_card, my_schedules), differing only in `Page` and text.
- Card-address builders `"{base}/x/{grant}#{secret}"` with
  `approvals_base_url.trim_end_matches('/')`: 6 (memory card_for, note_url,
  logins_card, schedules_card, task_login_card, google_card; plus live::url).
- Full HTML document assembly outside `card::page`: approval card_page (own
  CSP string identical to `my_schedules::headers`), memory card, live view
  (include_str + string replace).
- Two-tap HTML: `schedules_card::controls` and `logins_card::list` write the
  same `.sp`/`.sure` structure by hand.
- Row HTML `<div class=item><div><b><bdi>{name}</bdi></b><small>{state}</small></div>{sp}{sure}</div>`:
  schedules (x2), logins.
- `who/heading/note` triplet `<p class=who>..</p><h1>..</h1><p class=note>..</p>`:
  ~15 hand-written instances in credential_card.rs alone.
- Two escape functions: `pages::escape` (5 chars) and
  `approvals::render::text_html` (5 chars + hidden/bidi character markers +
  non-ASCII marking in addresses). Cards other than approval show untrusted
  text without the hidden-character markers.

## 5. Security invariants each card relies on

Common to all (except where noted):
- Secret only in the URL fragment, read by JS (`location.hash`), sent in the
  POST body; the GET shell holds nothing of the request; owner derived from
  the grant, never from arguments; one answer for every bad grant.
- CSP via `my_schedules::headers(nonce, framed)`: `default-src 'none';
  style-src 'unsafe-inline'; script-src 'nonce-..'; connect-src 'self';
  base-uri 'none'; form-action 'none'`, plus `frame-ancestors` added by
  `who_may_frame` (only Open WebUI origins), `Referrer-Policy: no-referrer`,
  `Cache-Control: no-store`, CORS `Access-Control-Allow-Origin: null` for
  framed routes (frames have an opaque origin).
- The nonce'd script means HTML injected through `innerHTML` can't run
  script; `default-src 'none'` stops it loading anything. Escaping is still
  the primary defence (CSS injection via `style-src 'unsafe-inline'` and
  markup spoofing remain possible if a fragment is mis-escaped).
- No links (`<a `) in a card; the test checks this **only on the GET shells**,
  not on `/state` fragments, where all the content is. Link-freedom of the
  fragments rests on escaping alone.
- Every word is the gateway's (ADR 0038/0040): untrusted text (schedule
  name/request, task title/request, step summaries, memory facts, agent
  display names, site hosts) is escaped and set apart (`<bdi>`, `dir=auto`,
  `.req` box), never in a label, heading's fixed words or button.
- Card tells the parent only a height via `postMessage` and reads no message.
- Audit before change, with ids, never text/values.

Card-specific:
- approval: hidden/bidi characters marked (`render::text_html`); JSON scope
  in `data-narrow`/`data-wide` is ASCII-escaped (`ascii_json`) and escaped;
  `WORDS` fixed per action; choices only from the person (`CallCx::chosen`).
- note: counts and name from the query are shown, never trusted; name
  stripped of controls, cut at 64, escaped.
- memory: forget-all refused on the card (no typed confirmation in a frame).
- logins: never a stored value; only validated host names; a site not in the
  person's list is refused.
- site login: typed values cleared from the DOM after save; stored only by
  `approve::fill`; never echoed; inputs `autocomplete=off`.
- google: opens nothing (sandboxed tab); the consent link is in the reply's
  text written by the relay; the card only says how things stand.
- live view: **weaker CSP**: `script-src 'unsafe-inline'` (no nonce), `img-src
  blob:`, `connect-src 'self' ws: wss:`, no `base-uri`/`form-action`. It sets
  all dynamic text via `textContent`, so it is safe as written, but it is the
  one card whose CSP would not catch an injection.

## 6. Observations relevant to a card model

- Every content-bearing card already follows the same protocol: static shell,
  then `POST <base>/state {secret, ...}` -> `{html, message?, state?}`,
  actions `POST <base>/<verb>` returning the same shape, redraw. The only
  per-card JS differences are: which inputs to collect, confirm style,
  polling, and "replace the frame with another card".
- The "html" field is the seam: a typed Rust tree can produce it without any
  JS change, card by card.
- Untrusted text appears in: h1 (schedule/task title), `.req` boxes,
  list-row titles, notes ("Asked of <name>"), history lines, `dl` values, the
  live view heading. Future cards (calendar event titles, mail subjects)
  add more of the same: a "text from outside" node type that always escapes
  and marks hidden characters would cover them.
