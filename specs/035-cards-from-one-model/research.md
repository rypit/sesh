# Research: Cards from one model

**Feature**: specs/035-cards-from-one-model · **Date**: 2026-12-04

Two read-only surveys on 2026-12-03: the existing cards
(`inventory.md` in this directory: every card's route, blocks,
actions, duplication and security invariants) and Open WebUI v0.13.5's
embeds and theming (its source at the `v0.13.5` tag).

## R1. How a card is defined: a typed tree rendered in Rust

- **Decision**: a closed `Card`/`Block` tree in
  `crates/sesh-gateway/src/pages/card/`, rendered to HTML by one module
  of hand-written Rust through one escape function. Cards keep today's
  protocol: a static shell, then `/state` returns the rendered fragment
  (`{html, …}`), and actions post to the card's existing handlers.
- **Rationale**: it slots into the `html` field every card already
  returns, so cards move one at a time; Rust tests keep asserting on
  HTML and can now check every fragment; escaping and hidden-character
  marking stay in Rust, in one function; "only the gateway's words" is
  a type rule (`Words` is `&'static str` or a fixed template).
- **Alternatives considered**: (b) the gateway sends a typed JSON
  description and one script draws it with `textContent`. Safe by
  construction for outside text, but it moves hidden-character marking
  and the words rule into JavaScript, can't be tested without a
  browser, and grows logic outside Rust (ADR 0002's spirit). Its
  benefit is reached in (a) by making `Outside` the only way a
  `String` reaches a card.

## R2. No template library

- **Decision**: no new dependency; the renderer is about 200 lines.
- **Rationale**: once the tree is the abstraction a library only
  writes tags; the escape must be sesh's own anyway (hidden and
  direction characters marked, which no library does); the repository
  already hand-writes its PDF and xlsx writers; constitution VIII
  ("adopt before build") is satisfied by the size of what is built.
- **Alternatives considered** (versions from crates.io, 2026-12-03; all
  licences on `deny.toml`'s allow-list):
  - maud 0.27 (compile-time macro, auto-escape, small, axum-core 0.5
    already in the tree; about one release a year). The choice if a
    library is wanted later.
  - askama 0.16 (compile-time templates in files, actively maintained,
    heavier; templates in files make "only the gateway's words" harder
    to review).
  - hypertext 0.12, markup 0.16, horrorshow 0.8 (small, small
    communities).
  - minijinja 3, tera 2 (runtime templates: no compile-time check,
    templates as data; rejected).
  - leptos/dioxus SSR (far too heavy; rejected).

## R3. One escape

- **Decision**: `approvals::render::text_html`'s rule (escape `& < > "
  '`, mark hidden and direction characters visibly, isolate direction)
  becomes the one escape, used for every `Outside` text; `pages::escape`
  goes.
- **Rationale**: two escapes today, and only the approval card marks
  hidden characters; calendar titles and mail bodies are the first
  third-party text on cards.

## R4. One card script

- **Decision**: one `CARD_JS` (in the card module, inlined with the
  page's nonce) drives every card from data attributes: load state,
  draw, wire `data-act` buttons, collect form fields, two-tap confirm
  for `data-danger`, replace the frame with another card, poll, show
  `<time>` in the person's locale, keep `details` open across redraws,
  tell the height. Cards carry no script of their own; the live view
  keeps its stream script beside it.
- **Rationale**: six copies of load-and-draw and four two-tap confirms
  today (inventory §4).

## R5. What Open WebUI does with a frame

- **Finding**: each embed is `FullHeightIframe` (`src` for a URL),
  sandbox `allow-scripts allow-forms allow-popups allow-downloads`, no
  `allow-same-origin`. Open WebUI sends nothing into it but `pong:ack`
  and a `payload` of `null`; it sets the height from
  `{type:'iframe:height'}`. Theme is passed only to MCP Apps and its
  own visualisation tool.
- **Consequence**: a card can't ask for the theme. Using the MCP Apps
  bridge is a larger boundary change, out of scope.

## R6. How Open WebUI themes itself

- **Finding**: the person's theme is in `localStorage.theme`
  (`system`, `dark`, `light`, `her`; OLED becomes `dark` with
  `themeColors`), applied as a class on `<html>`; not saved on the
  server, so the gateway can't read it. Colours are CSS variables:
  `--color-base-0…1000` read `--app-base-*`, falling back to
  `--color-gray-*` (oklch greys) and white/black; a two-colour theme
  sets `--app-bg`/`--app-fg` and mixes the scale from them with
  `color-mix`; the font is `--app-font-family`, then a system stack.
  Open WebUI always loads `/static/custom.css`, copied at start-up from
  `/app/build/static/custom.css` (empty in the image).
- **Decision**: the card style declares the same variables, with the
  same fallbacks and mixes, in a `:root` of its own; sesh mounts one
  `custom.css` read-only at `/app/build/static/custom.css`, and the
  gateway serves the same file to cards (`style-src 'self'` for it).
  An operator's overrides of these variables there reach both.
- **Alternatives considered**: linking Open WebUI's built CSS (hashed
  names per release, hundreds of KB, Tailwind classes churn, still no
  per-user colours); a CSS framework (Pico, simple.css, water.css:
  would be overridden to look like Open WebUI anyway).

## R7. Light and dark from Open WebUI's setting

- **Finding** (Chromium, tested): inside a cross-origin, sandboxed
  frame, `prefers-color-scheme` follows the frame element's used
  `color-scheme` when it is `light` or `dark`, and the OS when
  `normal`; changing it fires a live `change` event. Open WebUI sets
  `color-scheme` only on `textarea` and `select`.
- **Decision**: `custom.css` carries
  `html.dark iframe{color-scheme:dark} html.light iframe{color-scheme:light}`;
  cards declare `color-scheme: light dark` and an explicit background
  (Chromium paints an opaque background when the two differ).
- **Limit**: per-user colours, "Her" and OLED come through only as
  light or dark.

## R8. Open WebUI's native look

Values from v0.13.5 (`tailwind.css`, `app.css`, `ConfirmDialog`,
`ResponseMessage`, `Account`), the defaults behind the variables:

| Token | Light | Dark |
|---|---|---|
| Card background | base-0 `#fff` | base-900 `#161616` (OLED `#000`) |
| Text | base-900 `#161616`; muted base-500 `#9b9b9b`; label base-600 `#666` | base-100 `#ebebeb`; muted base-400 `#b4b4b4` |
| Card border | base-100 `#ebebeb`, radius 16px, padding 12px 16px | base-800 `#333` |
| Subtle panel | base-50 `#f8f8f8`, radius 12px | base-850 `#262626` |
| Main button | base-900 bg, white text, hover black | base-100 bg, base-900 text, hover white |
| Secondary button | base-100 bg, base-800 text | base-850 bg, white text |
| Buttons | 28px tall, radius 8px, padding 0 10px, 12px text, disabled 60% | same |
| Input | 28px, radius 8px, 8px padding, 12px; border base-100/50%, focus blue-400 `#51a2ff` | border white/4%, bg white/3%, focus blue-500 `#2b7fff` |
| Checkbox | 14px, radius 4px, checked blue-600 `#155dfc` | bg base-800, border base-600 |
| Danger | text red-800 `#9f0712` on red-50 `#fef2f2` | red-200 `#ffc9c9` on red-950/30% |
| Focus ring | blue-500, 2px | same |

Font: `var(--app-font-family, -apple-system), BlinkMacSystemFont,
'Inter', …, system-ui, …, sans-serif` (Inter only if installed; the
gateway serves no font).

- **Decision**: the card style uses these as the variables' fallbacks.
  specs/031 SC-005's 36-pixel minimum for the memory card's buttons
  stays (touch); other buttons take Open WebUI's 28 pixels, `.sm` 24.

## R9. The mail draft's Send

- **Finding**: `mail.draft` creates a Gmail draft (`POST …/drafts`) and
  returns its id; `mail.send` sends a new message. Gmail's
  `drafts.send` sends a stored draft by id; `drafts.delete` discards.
- **Decision** (spec FR-019a): the draft card reads the draft from
  Gmail when it loads and shows that; Send carries a digest of what was
  shown; the gateway, through `connectors/google.rs` (the one module
  reaching Google), re-reads the draft, refuses if it changed, audits
  the approval first (the row an approved `mail.send` writes, by the
  person), then sends it with `drafts.send`. Discard audits first and
  deletes. Both once only.
- **Rationale**: the person approves exactly what they read, even if
  the draft was edited in Gmail meanwhile.

## R10. Upgrade check for the theme variables

- **Decision**: `webui::THEME_VARS` lists the variable names cards rely
  on; `webui/switches.txt` notes them; `sesh doctor`'s
  `webui-features` fetches Open WebUI's page and its stylesheets and
  fails if any name is missing, and that `custom.css` is the mounted
  file with the colour-scheme rule.

## R11. Card screenshots, fast and deterministic

- **Decision**: fixtures in Rust beside each card; a gateway example
  (`cargo run -p sesh-gateway --example card-gallery -- <dir>`) writes
  each fixture as one self-contained HTML file (the shell with the
  rendered card in place, the shared style inline, no network, no
  script needed to draw it); a Node script with a lockfile-pinned
  Playwright screenshots `#card` in Chromium. `make screenshots` runs
  both inside the pinned Playwright container image
  (`mcr.microsoft.com/playwright:v<same version>-noble`, by digest),
  mounting the repository; CI runs the same target and
  `git diff --exit-code docs/screenshots/cards`.
- **Determinism**: same image (browser, fonts, freetype), the
  repository's DejaVu Sans set through `--app-font-family` (the theme
  variable an operator would use), locale `en-GB`, time zone `UTC`, a
  fixed clock in the fixtures and `page.clock` for `<time>` rendering,
  `reducedMotion: 'reduce'`, `deviceScaleFactor: 2`, screenshots of
  the `#card` element only (no page chrome), animations off. A check
  runs the tool twice and compares bytes.
- **Speed**: no Docker build and no stack: one cargo example (cached
  in CI) and one browser for every shot (~100), with pages loaded from
  files.
- **Publishing**: the person commits the regenerated files with the
  change; CI fails on a difference and uploads the fresh set as an
  artifact (user's choice, option A). A bot committing back was
  rejected: commits made with the workflow token start no CI, need
  `contents: write`, and fail for forks.
- **Alternatives considered**: screenshots in Open WebUI on a stub
  stack (realistic, but slow and not deterministic: stays the manual
  check in quickstart.md); the gateway's own CDP code driving the
  browser image (needs the image build); the runner's preinstalled
  Chrome (its version floats).

## R12. Icons

- **Decision**: Material Symbols Outlined (Apache-2.0, Google's
  `material-design-icons` repository), subset once by
  `scripts/subset-icons.py` (fontTools: instance the variable font at
  FILL 0, wght 400, GRAD 0, opsz 20; keep only the codepoints of
  `Icon`'s variants; drop ligatures; write WOFF2) into
  `crates/sesh-gateway/assets/card-icons.woff2`, with
  `card-icons.LICENSE` and `card-icons.SOURCE` (upstream path, commit,
  SHA-256 of the source file, the codepoints kept). The font is
  committed; nothing downloads it at build or run time. The gallery
  embeds it as a `data:` URL like DejaVu Sans, so screenshots stay
  deterministic.
- **Why codepoints, not ligatures**: the HTML carries no icon text (no
  stray words if the font fails, nothing for the escape to see), and
  the subset needs no ligature table.
- **Alternatives**: Material Symbols from Google Fonts' CDN (rejected:
  no CDN, constitution VII); SVG sprites inline (larger cards, an
  `<svg>` in every card the frame check must allow); Material Icons
  (older set, heavier, fewer of the icons above).
