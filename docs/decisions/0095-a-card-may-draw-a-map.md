# 0095. A card may draw a map: MapLibre, served by the gateway, over OpenFreeMap's tiles

- **Status**: Proposed
- **Date**: 2026-12-19
- **Feature**: specs/098-directions
- **Supersedes / Amends**: amends ADR 0041 (a card declared to draw a
  map carries a second script and a wider policy); amends ADR 0093 d4
  (the forecast's sheet is one of the rules a shell may carry)

## Context

The owner wants the route on an interactive map ("Interactive map"),
light in the light theme and dark in the dark, in the plain card style
he chose for the weather. OpenFreeMap serves OpenStreetMap's map as
vector tiles, free, with no key, no registration and no request limits,
and asks only for attribution. Vector tiles need a renderer in the
browser: MapLibre GL JS (BSD-3-Clause), which OpenFreeMap's own pages
use.

A card today has one script, `card.js`, with the shell's nonce, a
policy that lets it reach only the gateway (`connect-src 'self'`), no
pictures, no link and no style attribute (ADR 0041). The live view's
shell is the one that carries more, for its stream (ADR 0077).

## Decision

1. **The card model gains `Block::Route`.** It is the core's and names
   no feature: the places as outside text, numbers, the gateway's
   words, icons from the closed set, and the route's shape as numbers.
   `render.rs` draws the shape as a plain SVG line of numbers, with a
   ring where it starts and a dot where it ends, so the card is whole
   with no script: before the map loads, wherever it can't, and in
   every screenshot.
2. **A card that draws one says so** (`CardDecl::map`). Its shell
   carries the route's rules (`route.css`), MapLibre's stylesheet, and,
   after `card.js`, a second script with the same nonce: a module that
   imports MapLibre from the gateway and runs the core's own `map.js`.
   The walk fails a card that draws a route undeclared, and every
   other card's shell and policy stay byte for byte what they were.
3. **MapLibre is vendored**, at a pinned version, with its licence and
   each file's SHA-256 (`scripts/vendor-maplibre.sh`), and served by
   the gateway under `/card-map/` with `immutable` caching. Nothing is
   loaded from a CDN.
4. **The policy names exactly what the map needs**: a worker from the
   gateway or from a `data:` address (MapLibre makes one in a frame
   whose origin is opaque), `https://tiles.openfreemap.org` for the
   style, tiles, glyphs and sprites, and `data:` and `blob:` pictures.
   Scripts are still only the nonced ones and what they import.
5. **`map.js` reads the card's numbers and nothing else**: the line's
   coordinates and whether it is a walk. It draws OpenFreeMap's
   Positron or Dark by the person's theme, fits the route, keeps north
   up, takes no scroll-wheel zoom (the chat scrolls), and on any error
   before the map is ready leaves the plain line. It turns MapLibre's
   attribution control off, because that control writes the style's
   attribution into the page as HTML (words, and links, from outside);
   the credit is the script's own fixed text, set as text.
6. **What leaves**: the map's area and zoom, from the person's own
   browser to OpenFreeMap, when the card is seen. The home server
   fetches no tile.

## Alternatives considered

- **The plain line alone**: nothing leaves, no script; the owner chose
  an interactive map.
- **A map picture drawn by the gateway**: OpenStreetMap's raster tiles
  through a proxy (its policy discourages it) or a vector renderer at
  home (close to a maps engine).
- **MapLibre from a CDN**: a second origin for scripts and a page that
  changes when someone else's file does.
- **The map in a frame of its own**: one more page and grant for the
  same card.

## Consequences

- The gateway's binary grows by about 1.6 MB of MapLibre; a new version
  is a run of the script and a review of its diff in SOURCE.
- A map card's page reaches OpenFreeMap, a third party, from the
  person's browser, and OpenFreeMap's terms and uptime are the card's.
- The map's run in a browser can't be tested in CI without the network;
  the shell's tests check what it carries, and the PR records a check
  by hand.
