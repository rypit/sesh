# 0062. Open WebUI loads styles and fonts only from itself

- **Status**: Superseded by 0117
- **Date**: 2026-12-13
- **Feature**: specs/064-webui-styles
- **Supersedes / Amends**: amends 0025 item 5 and 0037 item 1 (the policy's text)

## Context

The threat model (F24) found that Open WebUI's policy left stylesheets,
fonts, `<base>` and framing open. A reply's `<style>` survives DOMPurify,
so it could load a stylesheet or font from another site and carry data
out in the address.

## Decision

The policy adds `style-src 'self' 'unsafe-inline'; font-src 'self'
data:; base-uri 'self'; frame-ancestors 'self'`. It still sets no
`default-src` or `script-src`, as specs/018 R5 chose, so Open WebUI's
own scripts are untouched.

## Consequences

- A reply can no longer load a stylesheet or font from another site, or
  change where its links point with `<base>`, and no other site can
  frame the chat.
- An operator's `custom.css` can't `@import` from another site.
- A click on a reply's link to another site still goes there; flagging
  those links is left for a decision.
