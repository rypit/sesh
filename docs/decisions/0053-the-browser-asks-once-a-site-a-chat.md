# 0053. The browser asks once a site, a chat, and the submit card says where a form sends

- **Status**: Proposed; amended by 0072
- **Date**: 2026-12-13
- **Feature**: specs/055-browser-asks
- **Supersedes / Amends**: the browser's asks (specs/010, specs/049): `browser.read` is now a change, and `browser.open` and `browser.read` ask for a new site

## Context

The threat model (F2) found that the agent's browser opened any public
address without asking, so an instruction in something the agent read
could send data away in an address. It also found (F7) that the submit
card didn't show where a form sends, and that a standing rule for a site
covered every form on it.

The person was offered three ways to treat a site the agent hasn't opened
before: ask every time, ask once a site in each chat, or an allow list.
They chose **ask once a site, a chat**, with Always allow.

## Decision

1. `browser.open` and `browser.read` ask, with the whole address, before
   a host not yet opened in this chat (a subdomain of an opened host
   counts as opened). Always allow is a standing rule for the site.
2. A chat is the agent and its chat; a scheduled or goal run with no chat
   is its own. Opened hosts are kept seven days.
3. `browser.click` doesn't follow a link to a site not opened in this
   chat; the agent opens it with `browser.open`, which asks.
4. `browser.submit` names `sends_to`, the host the form posts to, checked
   against the page; the card shows it as Sends to, and a submit rule is
   scoped by site and sends_to.

## Consequences

- An injected "open this address" now reaches the person first, with the
  address, in every new chat.
- A person reading the news through the agent is asked once per news
  site per chat; Always allow removes that for sites they trust.
- Redirects and script navigations after a page opens, and non-GET
  requests a page makes by itself, are not yet held (F1); the egress port
  still refuses the home network.
- A site is the exact host and its subdomains, not the registrable
  domain: `a.example.co.uk` doesn't cover `b.example.co.uk`.
