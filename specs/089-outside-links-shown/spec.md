# Spec: A link in a reply shows where it goes

- **Feature**: 089-outside-links-shown
- **Date**: 2026-12-15
- **Issue**: #200 ([rypit/sesh#200](https://github.com/rypit/sesh/issues/200)),
  a follow-up of the threat model (#162, finding F24's second half)
- **Decision**: ADR 0085 (proposed; the person picks among its options)
- **Builds on**: specs/018 research R5 (Open WebUI's content-security
  policy blocks outside images, media and frames), specs/035 (the
  operator's `custom.css`, which Open WebUI loads on every page)

## Why

Open WebUI's policy keeps a reply from loading anything from outside, but
a link still carries data out on one click: an agent turned by what it
read can write a link whose words look harmless and whose address holds
the person's data. The relay could rewrite links, but it misses
`agent-main`'s replies (no relay sees them), raw HTML and links split
across streamed chunks.

## What the person sees

1. After every `http` or `https` link in a chat message, the whole
   address it goes to, in brackets, a little fainter.
2. Nothing else changes: the link opens as before, in a new tab.

## Requirements

- FR-001 sesh's default `custom.css` carries a rule that writes each
  outside link's address after it, in Markdown and raw-HTML messages
  alike (`.markdown-prose`, `.markdown-prose-xs`).
- FR-002 `sesh doctor`'s `webui-features` fails, naming the rule, when
  the served `custom.css` lacks it outside comments, however spaced.
- FR-003 An operator's own `custom.css` stays theirs: sesh never writes
  it again (specs/035); the doctor says what to restore.

## Not in this change

- Asking before an outside link opens (a gateway page between the click
  and the site): see ADR 0085's alternatives.
