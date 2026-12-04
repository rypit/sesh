# Contract: a card page

Every framed card (every prefix `pages::framed_page` accepts):

## GET (the shell)

- `card::page(kind, label)`: `<!doctype html>`, `<meta
  name=color-scheme content="light dark">`, the shared style inline,
  `<link rel=stylesheet href="/theme.css">` (the operator's
  `custom.css`, served by the gateway), `#card` with the label and
  "Loading…", `#result`, and `CARD_JS` with the page's nonce.
- Headers: the policy `default-src 'none'; style-src 'self'
  'unsafe-inline'; script-src 'nonce-…'; connect-src 'self';
  img-src 'self' blob:` (live view only for `blob:`); `base-uri
  'none'; form-action 'none'`, and `frame-ancestors` from
  `pages::who_may_frame` only (unchanged, ADR 0037). No
  `X-Frame-Options` of a page's own.

## POST `/state` and actions

Answer `{html, message?, state?, digest?, replace?: {kind, address}}`;
`html` is one rendered `Card`. Errors are the gateway's words.

## Data attributes `CARD_JS` reads

| Attribute | On | Means |
|---|---|---|
| `data-act=<verb>` | button | post `{secret, action: verb, id, …collected}` to the card's action path |
| `data-id` | row | sent as the row's id |
| `data-collect="a b"` | button | include these fields' values |
| `data-danger`, `data-ask`, `data-go`, `data-keep` | button | first tap shows the question and "go"/"keep" in place; second acts |
| `data-replace` | button | the answer's `replace` address becomes the frame's |
| `data-poll` | `#card` | reload state every N s while the state is open |
| `data-at`, `data-style` | `time` | shown in the person's locale |
| `data-k` | `details` | kept open across redraws |

The card tells the chat its height after every draw and every
`details` toggle (`iframe:height`), and acts on nothing the chat sends.

## `/card-icons.woff2`

`GET /card-icons.woff2` on the approvals listener: the committed subset
font (`crates/sesh-gateway/assets/card-icons.woff2`, compiled in),
`font/woff2`, cached a year (`immutable`; its name changes with its
contents only through a release). The shell's style declares
`@font-face{font-family:sesh-icons;src:url(/card-icons.woff2)}`.

## `/theme.css`

`GET /theme.css` on the approvals listener: the bytes of the mounted
`custom.css`, `text/css`, `cache-control: no-cache`; 200 with an empty
body if none is mounted. Read-only; nothing writes it.

## Checks (`every_frame_in_the_chat_is_a_card`, extended)

For every prefix: the shell has the shared style, the theme link, no
script but the nonce'd one, no `<a `; and every card's `/state` (from
a fixture with hostile outside text: markup, a link, `javascript:`,
hidden and direction characters, an instruction) has no `<a `, no
`<script`, no `on…=` attribute, no unescaped `<` from outside text, and
every hidden character marked.
