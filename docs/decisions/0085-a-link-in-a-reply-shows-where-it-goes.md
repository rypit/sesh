# 0085. A link in a reply shows where it goes

- **Status**: Proposed (waiting on the person's choice among the options)
- **Date**: 2026-12-15
- **Feature**: specs/089-outside-links-shown
- **Supersedes / Amends**: none (adds to specs/018 R5 and specs/035)

## Context

Open WebUI's content-security policy (specs/018 R5) keeps a reply from
loading outside images, media and frames, so nothing leaves without the
person doing something. A link still carries data out on one click, and
its words can say anything (threat model F24, issue #200). The relay
could rewrite links, but it misses `agent-main`, which no relay sees,
raw HTML, and links split across streamed chunks; specs/018 rejected
relay rewriting for images for the same reasons.

## Decision (option A, as drafted)

sesh's default `custom.css` carries a rule that writes, after every
`http` or `https` link in a chat message, the whole address it goes to.
The browser draws it, so it holds for every model, Markdown or raw HTML,
however the reply was streamed. `sesh doctor`'s `webui-features` fails
when the served stylesheet lacks it.

## Options

- **A. Show the address after the link (this draft).** Covers every
  reply, no new component, nothing to maintain on an Open WebUI upgrade
  but the selector. It only shows: one click still goes. Long addresses
  make replies untidy, and a bare link shows its address twice. The
  operator can remove it from their `custom.css` (the doctor then fails).
- **B. Ask before an outside link opens.** The relay rewrites each
  outside link to a gateway page that shows the whole address and opens
  it only on the person's press. Stops a one-click leak, but misses
  `agent-main` (unless PR #214's `router-gate` also rewrites), raw HTML
  and split links, and the gateway then sees every address the person
  opens.
- **C. A and B together.** The page for relayed replies, the shown
  address for the rest.
- **D. Accept the risk.** Document it: links work as in any chat app.

## Consequences (option A)

- Every outside link in a reply is longer on screen.
- A link that only opens a page (no data in its address) shows that,
  which also tells the person where they're going.
- The rule relies on Open WebUI's `.markdown-prose` classes; an upgrade
  that renames them silently drops the rule's effect, which the doctor
  can't see (it checks the stylesheet, not the page). `webui/switches.txt`
  is where an upgrade notes such a change.
