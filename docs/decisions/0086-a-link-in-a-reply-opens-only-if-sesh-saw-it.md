# 0086. A link in a reply opens only if sesh saw it

- **Status**: Proposed
- **Date**: 2026-12-15
- **Feature**: specs/090-reply-link-check
- **Amended by**: ADR 0092 (decision 4: the connect card opens an
  outside address too, a fixed one of the core's own, by a button);
  ADR 0109 (decision 1: the turn checks every reply, streamed, whole
  or a background run's, by the streaming check alone)
- **Supersedes / Amends**: amends ADR 0043 (the core gains `core/links/`
  and a core card, `link`); takes option B of issue #200 (specs/018 R5's
  alternatives)

## Context

An agent that read a hostile page can put what it read into a link's
address and give the link an innocent name (threat model F24). Open
WebUI already blocks outside images; a link needs one click. Marking
every outside link (option A, draft PR #218) is simple but teaches the
person to click through. Most links an agent writes are to pages a tool
returned, or ones the person sent, and those carry nothing new.

## Decision

1. **The relay checks every address in a reply** (`core/links/`):
   wherever a renderer could follow one (Markdown destinations and
   definitions, autolinks, bare addresses, HTML attributes, CSS
   `url()`), after decoding character references and escapes as a
   renderer would. The scheduler checks a background run's reply
   before posting it.
2. **What was read passes.** Each run keeps, in memory, the addresses
   in its tool results and in the person's messages; an address in that
   set passes. Nothing else does, however ordinary it looks. An address
   the agent wrote in a call's arguments isn't taken from that call's
   result, and a script's output is the agent's own: each call the
   script makes is noted as it returns.
3. **ClearURLs' rules are adopted as data.** Its `data.min.json` (LGPL
   3.0, kept as it is with its licence beside it) normalises both sides:
   trackers removed, redirect wrappers unwrapped. A passing link is
   given back cleaned. One module, `core/links/clean.rs`, reads it. A
   wrapper ClearURLs can't unwrap, or a provider it blocks whole, is
   stopped even when read.
4. **Anything else opens through a core card.** The address is replaced
   by the address of a person's page (`/p/core/link/…`) whose grant
   holds it. The page shows the site, the whole address as outside text
   and why it was stopped, with one button that opens it (web addresses
   only, without a referrer). Opening it is audited without the address.
5. **No address leaves the machine to be checked.** The only list of
   bad sites is the operator's own file, `bad-sites.txt`, empty by
   default. Safe Browsing or a fetched blocklist would be a new outside
   service and needs its own decision.
6. **A stream is held back by the word.** Text is released up to the
   last space that no possible address crosses; a word longer than 16
   KiB is checked as it stands, an open address in it stopped.

## Consequences

- Links from search results, pages read and the person's own messages
  work as before, cleaner. A link the model wrote from memory (a docs
  page it knows) takes one more click, on a page that says why.
- `agent-main`'s replies don't pass the relay and aren't checked;
  option A (#218) can still cover them.
- An agent can still choose among addresses a hostile page listed: a
  covert channel of a few bits a link. A model that judges links
  (Prompt Guard 2) is left out for now.
- ClearURLs' rules are a snapshot; updating them is a change to this
  repository, reviewed like any other.
