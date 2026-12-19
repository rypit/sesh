# Research: what Google's side is, as read on 2026-12-18

Read through a fetch that summarises a page (this session's network
refuses the documentation's host to a plain download), so labels and
addresses here are as that reader returned them, asked for verbatim.
Nothing was tried with a Google account.

## R1. Making the client

Source: "Configure the Google Workspace MCP servers"
(`developers.google.com/workspace/guides/configure-mcp-servers`).

- **Quick setup for personal use**: "Open Personal mode onboarding in
  the Google Cloud console", at
  `https://console.cloud.google.com/auth/overview/personal?apis=ws,wsmcp,tasksmcp&clientType=web&isAgent=true`
  (a Web application client is pre-selected). Then: "In Select
  Project, select an existing personal-mode project or click Create a
  new project"; a Name; "in Authorized redirect URIs, click + Add URI";
  "Use this client for an AI-powered agent" stays selected; "select I
  agree to the Google API Services: User Data Policy., and click
  Continue"; "Copy your Client ID and Client Secret".
- "The console enables core Google Workspace APIs and MCP services in
  your project and creates your OAuth client." The client "works only
  for your Google Account and doesn't require app verification or
  separate OAuth consent screen setup."
- **By hand**: enable the MCP services and the product APIs (the page
  links `https://console.cloud.google.com/flows/enableapi?apiid=<ids,
  comma-separated>`); set up the consent screen in Google Auth
  Platform (Branding, Audience, Data Access); "If you selected
  External for user type, add test users"; create the client at
  Google Auth Platform > Clients > Create Client.
- Service ids the page lists: `gmailmcp`, `drivemcp`, `docsmcp`,
  `sheetsmcp`, `slidesmcp`, `calendarmcp` (each `.googleapis.com`) and
  `people.googleapis.com`; product APIs `gmail`, `drive`, `docs`,
  `sheets`, `slides` (each `.googleapis.com`),
  `calendar-json.googleapis.com` and `people.googleapis.com`.
- **Decision**: the card's steps are the quick setup's, and its button
  opens that page. A client made by hand is one closed section: what
  it must be, and the button that turns this feature's services on.
- **Not known**: exactly which services the quick setup turns on. So
  the turn-on button is offered wherever a refused call is explained.

## R2. The client's page, and the redirect address

Source: "Manage OAuth Clients" (`support.google.com/cloud/answer/15549257`).

- Clients are listed at Google Auth Platform > Clients. The support
  page links it as `https://console.developers.google.com/auth/clients`
  and the MCP guide links its Create Client page as
  `https://console.cloud.google.com/auth/clients/create`; sesh uses
  `https://console.cloud.google.com/auth/clients`, the same path on
  the host every other page here is on.
- "Redirect URIs must use the HTTPS scheme, not plain HTTP"; localhost
  addresses are exempt, also by IP; a host can't be a raw IP address
  otherwise; its top-level domain must be on the public suffix list;
  no fragment, no wildcard, no userinfo.
- "It may take 5 minutes to a few hours for changes made to these
  settings to take effect."
- A client's secret can be seen "once, at the time of its creation";
  afterwards only its last four characters.
- **Decision**: `Redirects::HttpsOrThisMachine` on Google's authority,
  checked with the `psl` crate the gateway already has. sesh's default
  (`http://127.0.0.1:7002`) passes; `http://100.x.y.z:7002` and
  `https://sesh.lan` don't, and the card says so.

## R3. Google's error pages and answers

Source: "Using OAuth 2.0 for Web Server Applications"
(`developers.google.com/identity/protocols/oauth2/web-server`).

- On the consent page: `redirect_uri_mismatch` (the address isn't
  among the client's authorized ones), `invalid_client`,
  `deleted_client` ("Deleted clients can be restored within 30 days of
  the deletion"), `admin_policy_enforced` (a Workspace administrator's
  policy), `org_internal`, `disallowed_useragent`, `invalid_request`.
- Sent back to the app when the person doesn't approve:
  `error=access_denied`.
- At the token endpoint: `invalid_grant` for a code that is no good.
- People may allow only some of what is asked: the app must check.
  sesh already keeps nothing unless every declared scope was granted.
- **Decision**: the card lists `redirect_uri_mismatch`,
  `invalid_client`, `deleted_client`, a blocked account and
  `admin_policy_enforced`. `/grant/back` knows `access_denied` and
  `admin_policy_enforced`.

## R4. A grant that stops working, a call refused

Sources: "Using OAuth 2.0 to Access Google APIs"
(`developers.google.com/identity/protocols/oauth2`), and the MCP
guide's troubleshooting.

- A project whose consent screen is External and in "Testing" "is
  issued a refresh token expiring in 7 days". A refresh token unused
  for six months stops working; so does one with Gmail scopes when the
  password changes.
- "Tool calls fail with 401 or 403 errors": incomplete sign-in,
  missing scopes, "Disabled API or MCP service: Enable both the MCP
  service and the product API in the project that owns the client",
  or the client lacks "Use this client for an AI-powered agent"
  (then "requests return a generic invalid token error").
- **Decision**: the by-hand section says the seven days; the connected
  card's section lists the two causes sesh can't see (services off,
  the agent setting off) with a button for each.

## R5. How a card opens Google's page

- Cards carry no link (`render::check`); an outside address opens only
  by a button whose press the core answers (`Target::Out`, specs/090).
  That target leaves the page when the card is the person's own page,
  which would take the steps away from the person following them.
- **Decision**: a second target, `Target::Beside`, drawn as
  `data-out=beside`: the same press and answer, always a tab of its
  own. The script still opens only `http` or `https`, with no referrer
  and no opener.
- **Alternatives**: the address as text to copy (not a link where one
  helps); an `<a>` on the card (the card model's one rule against
  links, and an address in the page before any press).

## R6. Where the words live

- **Decision**: with the authority, in `core/seams/oauth.rs`: they are
  about Google's pages and nobody else's, and that seam already holds
  Google's addresses. A feature adds only what it needs turned on,
  beside its host. The connect card stays the core's and names no
  vendor: it draws whatever setup the grant's authority declares.
- **Alternatives**: words in each Google feature (six copies of one
  procedure); a `docs/` page (not where the person is); a `sesh
  google` command (the CLI holds no feature's code, and the person at
  the card has no terminal).
