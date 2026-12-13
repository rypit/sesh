# Spec: Open WebUI loads styles and fonts only from itself

- **Feature**: 064-webui-styles
- **Date**: 2026-12-13
- **Threat model**: finding F24 (the part that leaves Open WebUI's scripts alone)
- **Decision**: ADR 0062 (amends ADR 0025 item 5 and ADR 0037 item 1)

## Why

Open WebUI's policy limits images, media, frames, requests and forms,
but not stylesheets, fonts, `<base>` or who may frame the chat. A
reply's HTML is cleaned by DOMPurify, which keeps `<style>`, so a reply
could `@import` a stylesheet or load a font from another site with what
the page holds in the address.

## What changes

`webui::content_security_policy` adds:

- `style-src 'self' 'unsafe-inline'`: Open WebUI's own and inline
  styles, nothing from another site.
- `font-src 'self' data:`: Open WebUI's fonts (it ships them under
  `/assets/fonts`) and inline ones.
- `base-uri 'self'`.
- `frame-ancestors 'self'`: no other site frames the chat.

Still no `default-src` or `script-src` (specs/018 R5), so Open WebUI's
scripts, workers and its code preview work as before.

## Requirements

- FR-001 No stylesheet or font is loaded from another site.
- FR-002 A `<base>` can't send the page's links elsewhere.
- FR-003 No other site can frame Open WebUI.

## Consequences for an operator

An `@import` or font from another site in `custom.css` no longer loads;
copy the file next to `custom.css` instead.

## Not checked here

Open WebUI wasn't run in a browser for this change (none here). Before
merging, open the chat once and look for refused loads in the console.

## Left for a decision

- Flagging a reply's links to other sites before they open (a click on
  one still carries what's in its address).
- `default-src` / `script-src` for Open WebUI's own scripts.
