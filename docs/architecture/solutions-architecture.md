# sesh — Solutions Architecture

This document is sesh's design source (ADR 0001). Changes to it go
through pull requests like any other change. If one adds, removes or
renames a component, or changes what talks to what, update the diagram in
the same change (see [README.md](README.md) in this folder).

## Overview

sesh is a local-first agent platform for one household: AI agents that
act on each user's behalf through a single trusted gateway, so no agent
ever holds a secret. It is assembled mostly from existing open-source
parts; the custom work is the gateway, a core and its features.

sesh runs in two modes on the same stack:

- **Operator mode:** the admin sets up and maintains sesh (adding users,
  rotating secrets, updates) with Claude Code skills that drive a `sesh`
  admin CLI. No agent can reach this tooling.
- **Assistant mode:** always-on agents for each household user, each
  agent one person's (ADR 0022). People reach them through sesh's own
  chat app (ADR 0117), for Muse-style tasks: browsing, documents, news, errands.

**Goals**

- Each user gets isolated agents. Nothing is shared between users: no
  shared agent, account or data pool (ADR 0022).
- Agents can use a browser and log in to sites without ever seeing
  credentials.
- Inference engines can be swapped without touching clients.
- It builds now on an M5 Max 128GB MacBook Pro, and runs long-term on a
  Mac mini or Studio with under 128GB.

**Non-goals**

- Cloud models or hosted agent platforms.
- Moving money, trading, or sending as a user without approval.
- iMessage, home automation, GitHub integration and a dev-mode coding
  harness (deferred).

## Requirements and design principles

Every design choice below traces to one of these eight rules. When an
implementation choice conflicts with one, the rule wins.

1. **One way out.** Agents reach accounts, data, memory, documents and
   the browser only through the gateway's tools. Agents have no
   built-in terminal, file or web tools.
2. **Agents never see secrets.** Credentials live in Infisical and are
   used by the gateway alone. Logins are filled into the browser by the
   gateway, never typed by the model.
3. **Agents are untrusted.** Any agent can be manipulated by an email, a
   web page or another agent. Isolation and approvals are enforced in the
   control plane, never in prompts.
4. **Per-user isolation.** Each agent belongs to one user and can reach
   only that user's accounts, memory and documents; only that user may
   chat with it or approve what it does. Nothing is shared.
5. **Side effects need approval.** Purchases, sends, deletes and other
   external changes pause for a human yes, delivered through ntfy by the
   gateway.
6. **Local-first.** All inference and data stay on the home server.
   These exceptions are named:
   - search engines, behind SearXNG;
   - the content-free iOS wake-up through ntfy.sh;
   - a person's own Google Calendar, Gmail, Drive files, Google Docs,
     Google Sheets and Google Slides, reached only by the gateway through Google's
     hosted MCP servers, with that person's own grants (ADR 0045,
     ADR 0047);
   - a person's own Google contacts, reached only by the gateway
     through Google's People API, because Google's server for
     contacts cannot write (ADR 0046).
7. **Adopt before build.** Use existing open-source components. Build
   only the gateway and the features no project provides.
8. **Swappable inference.** Clients call model aliases (`agent-main`), so
   the engine behind them can change without client changes.

**Constraints**

- Bare metal is for the inference server only, when it needs the GPU
  (for example oMLX on Metal). Everything else runs in containers.
- The always-on server targets 64GB of unified memory. Peak use is
  planned at about 45–50GB.

## Architecture overview

sesh is organized by trust. People reach untrusted agents through
channels, and agents reach every resource only through the trusted
control plane.

![sesh architecture: six zones by trust, with the gateway's core and features drawn inside the control plane](../architecture.svg)

Requests flow top to bottom. The gateway is drawn with its core and
its features inside it: a feature's code is trusted, the service it
reaches is not. The Resources of the catalog below are the band of
outside services, each reached only by its feature, and what one
returns is content, never instructions; the gateway's own database
and Postgres are drawn in the control plane. The dashed accent paths are the control
plane's own channels: approvals and one-time links go from the gateway
to people through ntfy, and a schedule's results go from the gateway into
the person's own chat in the chat app (ADR 0029, ADR 0117), never
through an agent.

### The gateway: a core and features (ADR 0043)

The bottom panel of the diagram is the gateway's own view. The gateway
is two parts, each its own crates (ADR 0110): the program
(`crates/sesh-gateway/`) builds the core's kernel, registers the list
of features (`crates/sesh-features/`) and serves the ports.

- **The core** (`crates/sesh-gateway-core/`) names no feature. Its
  kernel runs every action from every surface: it authorises the actor
  (an agent, a person on a card, the operator, the core itself), derives
  the owner, applies a gate only to an agent's change, audits a change
  before it acts, records a change that reaches outside before it runs
  and settles it after (done, failed or unknown, with the provider's id;
  a restart leaves it unknown and the agent is told; ADR 0101), executes
  in one transaction bound to the owner and records. Four things each
  have one place in it (ADR 0107): where an ask, a list row, a service's
  confirmation or an outside operation stands is its own module's to say
  and to change; a call that runs later on the person's yes (an approved
  ask's, a confirmed step's, an approved list row's) runs through one
  path that makes the checks again; one method opens a feature's context
  and wakes the deferred worker after its commit; and a core step
  outside the action path that changes something has its audit row
  first, or is not made. Around it: runs (a chat, a feature's source or a person's
  answer starts one, and a run's kind is the feature that started it: the core names no schedule and no job,
  and what differs between their runs is what each declares, ADR 0108; which runs an agent is in is decided in one module:
  a chat has its agent to itself and its background runs give way to it, an agent has up to three
  background runs in progress (a setting), one for each piece of work, and
  the scheduler's one pass starts each run on its own and waits on none, ADR 0100, ADR 0111)
  and the scheduler; the turn (one module puts together every request
  to an agent's runtime, for a chat, a background run and the test
  stack's chat alike: what the gateway says first, the reply reduced
  and its links checked, the steps after it; a run ends in one place,
  which forgets what it read; ADR 0109); the chat app's API (`/api` on
  the chat listener: who is signed in, each person's chats in their
  folder, a reply streamed as events, a card's answer, files; ADR 0117);
  the agent's surface (one
  MCP tool per action and, for an agent granted scripts, `execute` and
  the executor's `/call`; ADR 0044); effects and notices;
  the card model, its grants and routes; the index; file references;
  hooks; deferred work under one supervisor; the operator's generic
  commands; standing rules, asks and the audit log; sessions and the
  egress port; and the seams the core and several features share
  (Postgres, Infisical, ntfy, the model router, the runtimes, the
  executor, the converter).
- **Features** (`crates/features/<id>/`), each one crate built from
  the core's alone, with one declaration, listed once in
  `sesh_features::REGISTRY`: `memory`,
  `library`, `past_chats`, `web`, `wiki`, `weather`, `places`, `directions`, `news`,
  `files`, `browser`, `schedule` and `job` (and, on a test stack only,
  `testgate` and `testcred`). A feature declares its actions (each a
  read or a change, with its ask and standing rules), its tables, the
  outside services it reaches through its own seam (`client.rs`), its
  credentials, cards, hooks, findable kinds, files, deferred work,
  settings, the runs it starts and its session. Its tools (for agents),
  cards (for people) and commands (`sesh <feature> <action> <owner>`,
  for the operator) all run through the kernel. It names no other
  feature but through that one's declaration, and is removed by deleting
  its folder, its registry line, its fake and its eval task.

Every table that once listed features (tool names, approval words,
card kinds, index kinds, jobs) is derived from the declarations, and the
conformance walk checks every declared action from every surface.

## Component catalog

sesh has 19 components across six zones. Four are custom builds (marked
**build**); the rest are adopted and configured.

| Component | Zone | Role | Technology | Runs as | Key configuration |
| --- | --- | --- | --- | --- | --- |
| Chat app | Channels | Sign-in and chat for each person's agents | sesh's own page (`app/`: HTML, CSS and ES modules, no build step, no package), served by the gateway image's `app` command | Container (`chat-app`), read-only, no secret, no data | On `127.0.0.1:31337` (network `app-edge`); serves the page from files embedded at build time and forwards `/api/` and `/theme.css` to the gateway's chat listener (network `app`), so page, sign-in and API are one origin (ADR 0117); an installable web app; the page loads nothing from outside its origin, under a content-security policy of `default-src 'self'`, `frame-ancestors 'none'` and frames only from the cards' origin; the gateway keeps who is signed in: passwords as Argon2id hashes, passkeys through webauthn-rs 0.6 (pure Rust), a first sign-in link from `sesh user add` or `sesh user link` (24 hours, one use), and a sign-in that lasts 30 days since its last use; every `/api` request but signing in needs its `Origin` in `[gateway] app_origins`, the page's header and the sign-in, and its owner is the sign-in's; https off the host's loopback address; the operator's `theme.css` (written once by `sesh init` from `deploy/app/theme.css`) is served by the gateway at `/theme.css` to the page and the cards; checked by `sesh doctor`'s `chat-app`, `chat-signin` and `app-origins` (**build**) |
| ntfy | Channels | Approvals, one-time links and alerts, from the gateway only | ntfy (self-hosted) | Container | Auth required, deny by default; topic per user; action buttons; iOS upstream = ntfy.sh |
| Agent runtime | Agents | Agent runtime for each user's agents | The Agents SDK in workerd (`runtime/`, ADR 0027) | Container per agent (`runtime-<agent>`), read-only, stateless | Three workers: `ingress` (the API key), `agent` (no secret), `egress` (the gateway token and router key; reaches only the gateway's agent port and the model router); no built-in tools, the gateway's MCP tools only; optional SDK modules refused at build |
| Gateway | Control plane | Single path to every resource: a core that runs every action (scoping, gates, audit before a change) and features, each one folder (ADR 0043) | Rust; `@cloudflare/codemode` runtime in a workerd executor for each agent granted scripts | Container | Token per agent; MCP over Streamable HTTP, one tool per action; a granted agent's scripts run in its own untrusted workerd executor container, with no network or secrets (ADR 0044); see The gateway: a core and features (**build**) |
| Infisical | Control plane | Secrets and site logins, per agent | Infisical (self-hosted) | Container | Project + machine identity per agent; read only by the gateway |
| Audit log | Control plane | Append-only record of every gateway action | Postgres table | Shared Postgres | Insert-only grants; 365-day retention (`audit.retention_days`); agents cannot read |
| SearXNG | Resources | Web search | SearXNG | Container | JSON output; reachable from the gateway only |
| Kiwix | Resources | Offline Wikipedia | kiwix-serve + ZIM files | Container | Text-only English Wikipedia (~50GB); quarterly refresh |
| Weather + places | Resources | Forecasts; places and addresses | Open-Meteo (its forecast API), Nominatim (OpenStreetMap) | Open-Meteo by the `weather` feature; Nominatim by the core's shared map lookup (`core/seams/geocode.rs`), for `places` and `weather` (ADR 0051) | No keys; sesh keeps no home: a forecast and a nearby search are for the place the agent names, or its coordinates, which it takes from the chat or the person's memories; a name (an address, town or postcode) is looked up whole first, in the same call, and the result says what was found (specs/053, ADR 0051); a forecast is metric or imperial, as the agent asks (`units`) or else as the operator's `[features.weather] units` says (specs/050); a forecast the agent asks to show (`card`, only when the person asked about the weather) shows its card (the weather now, twelve hours, the days asked for), read again from Open-Meteo each time it is drawn, for what `weather` keeps of the forecast for a day, the owner's alone, and from what was kept if that fails (specs/097, ADR 0093) |
| Directions | Resources | A route by car or on foot, and its map on a card | FOSSGIS's public OSRM servers (OpenStreetMap's data); OpenFreeMap's vector tiles, drawn by MapLibre GL JS | OSRM by the `directions` feature's seam (`features/directions/client.rs`), no key and no fallback, at one request a second across the install (ADR 0094); MapLibre vendored and served by the gateway (`core/cards/map.rs`), the tiles fetched by the person's browser when a map card is seen (ADR 0095) | Places by the shared map lookup or `lat,lon`; drive or walk; no live traffic; 50 routes a person a day (`[features.directions] per_day`); a route the agent asks to show (`card`, only when the person asked for directions) is kept a day, the owner's alone, and shown with the minutes, a map over the route's own line, its steps and buttons that open it in Apple Maps, Google Maps or Waze, only at the origins the card declares (ADR 0096; specs/098) |
| Google Calendar | Resources | A person's own calendar: events, free time, and changes on their yes | Google's hosted Calendar MCP server and Google's OAuth endpoints (ADR 0045) | Outside the home; reached by the `google_calendar` feature (`client.rs`) and the core's one OAuth seam (`core/seams/oauth.rs`) | A grant per person from their own OAuth client, consented to on the core's connect card; the client is typed once and serves every Google feature, each of which still has its own consent and refresh token; all in Infisical, read only by the gateway; Google's own confirmation shown on the core's card and answered only by the person |
| Google Drive and Docs | Resources | A person's own files: found and read, and a Google Doc written or edited on their yes | Google's hosted Drive and Docs MCP servers and Google's OAuth endpoints (ADR 0045) | Outside the home; Docs reached by the `google_docs` feature (`client.rs`), Drive by the core's seam `core/seams/google_drive.rs` that `google_docs` maps (and Sheets and Slides ask a file's owner, ADR 0083), and the core's one OAuth seam | A grant of its own per person (the calendar's gives it nothing): reading any file they can, editing a Google Doc, creating a file; nothing is stored or indexed; no sharing, moving or trashing; Google's own confirmation, for an edit or for a read of what others shared, shown on the core's card and answered only by the person |
| Gmail | Resources | A person's own mail: found and read, drafted, sent on their yes or under their rule for those recipients, archived, labelled or trashed on their yes | Google's hosted Gmail MCP server and Google's OAuth endpoints (ADR 0045) | Outside the home; reached by the `google_mail` feature (`client.rs`) and the core's one OAuth seam | A grant of its own per person (`gmail.modify` alone: never settings, never deletion for good); nothing of a message is stored or indexed, only when each plain draft was left, for a bound of 20 an hour by default (specs/082); an attachment that arrives is named, never read; a file the person gave the chat may be attached, each named on the ask; no filter, no forwarding as Gmail does it, no spam or trash read; Google's own confirmation, for a send or a trashing, shown on the core's card and answered only by the person |
| Google Sheets | Resources | A person's own spreadsheets: a range read exactly, and cells written, rows added, a range emptied, a tab or rows and columns added, each on their yes | Google's hosted Sheets MCP server and Google's OAuth endpoints (ADR 0047) | Outside the home; reached by the `google_sheets` feature (`client.rs`) and the core's one OAuth seam (`core/seams/oauth.rs`) | The person's own grant, scopes `spreadsheets` and `drive.metadata.readonly` (the owner shown on every change card, through the core's Drive seam, ADR 0083); a spreadsheet is found and created through Drive, not here; cells are outside text; no action takes a batch-update request |
| Google Slides | Resources | A person's own presentations: the slides listed, one slide's text boxes and notes read, and a slide added, a box's text replaced, a text replaced everywhere, a slide moved or removed, each on their yes | Google's hosted Slides MCP server and Google's OAuth endpoints (ADR 0047) | Outside the home; reached by the `google_slides` feature (`client.rs`) and the core's one OAuth seam (`core/seams/oauth.rs`) | The person's own grant, scopes `presentations` and `drive.metadata.readonly` (the owner shown on every change card, through the core's Drive seam, ADR 0083); a presentation is found and created through Drive, not here; slide text is outside text; every request of a batch update is built by the feature, none taken from an agent; no thumbnail |
| Google Contacts | Resources | A person's own contacts: found and read, and added, changed or removed on their yes | Google's People REST API and Google's OAuth endpoints (ADR 0046) | Outside the home; reached by the `google_contacts` feature (`client.rs`) through the core's `cx.rest`, and the core's one OAuth seam | A grant of its own per person (`contacts` alone: never "Other contacts", never a directory); the one REST API of Google's the gateway calls, until Google's server for contacts can write; nothing is stored or indexed; a change carries the mark of a read made in the same call, so it overwrites nothing it didn't read; no group, photo or merge |
| Miniflux | Resources | Feeds (RSS, Atom) each user follows | Miniflux (ADR 0009) | Container | User per owner, managed by the gateway; reachable from the gateway only (`feeds` network); publishers only through its proxy (ADR 0071) and its own database network to Postgres (see Network layout); agent adds need approval; web UI not published |
| Converter | Resources | Reads every file a person sends or keeps: text, OCR for scans and long PDFs (in batches), a photo's facts; strips a photo's place before it leaves sesh | `sesh-converter`, a Rust binary over Tesseract, Poppler, ExifTool and libheif (ADR 0102) | Container, untrusted | No secret, a read-only root, a fresh scratch directory per request, no network but `convert`, shared with the gateway alone; reached only by `core/seams/converter.rs`, which keeps a fixed set of typed fields; runs nothing a file holds |
| Browser | Resources | Logged-in browsing, `read(url)`, downloads and uploads, live view and takeover in the chat (an address bar, the pointer, the keyboard; a pointer drawn over the picture) | Chromium (Debian), headed on a virtual display of its own (Xvfb) and undisguised, driven by the gateway over CDP (ADR 0013, ADR 0050) | Hardened container per agent, one network to the gateway; the display listens on no network | Profile per agent; fresh context per read; online only through the gateway's egress proxy, which refuses home-network addresses; logins filled by the gateway; downloads kept by the gateway as file references |
| Gateway database | Resources | The core's tables and each feature's (schedules, jobs, files, the index, the record of every change to a person's folder); files' bytes are on the gateway's own volume (`gateway-data`), a folder for each owner (ADR 0102), and so are each person's memory, schedules and skills, as plain files in a folder of theirs that is its own git repository (specs/119, ADR 0113) | Postgres, the `gateway` database, one fresh schema from the features' declarations (ADR 0043 d25, d30) | Shared Postgres | Every feature table has an owner under forced row-level security; the kernel binds each action's transaction to one owner (ADR 0043 d24); only the core's sweeps see every owner, on their own login, `sesh_sweeper` (ADR 0082) |
| Index and search | Resources | Finding anything a person has: facts, files, documents | The core's index (`core/index/`) and the `library` feature, over two tables (Postgres full-text + pgvector) (ADR 0034) | Part of the gateway | One owner per row; a feature declares what it makes findable; a search matches an exact phrase, the words and the meaning, fuses the three and reranks; items may carry a time to live |
| Postgres + Redis | Resources | Storage for the adopted services and the audit log | Postgres 16 + pgvector; Redis, one instance per service | Container | One Postgres server; each service logs in as its own role, owning only its database, never the superuser; a Redis per service (Infisical), each reachable only from it (ADR 0010). Backs memory, files' entries, sign-ins, LiteLLM, Miniflux, Infisical and the audit log |
| Inference server | Inference | Serves models behind aliases (OpenAI-compatible API) | Any OpenAI-compatible server (for example oMLX, Ollama, llama.cpp, vLLM) | Bare metal | Alias `agent-main` for chat; `sesh-embed` and `sesh-rerank` for search's embedding and reranking models (ADR 0034). All three, the embedding model's vector size and each model's context limit are required at setup: `sesh init` writes nothing without them and `sesh up` doesn't start (ADR 0035). `sesh setup` asks the server itself for its model list and measures the embedding model's vector size, by the OpenAI-compatible API only and from the CLI's one module for it; a context limit the list carries is offered, and the operator confirms it (ADR 0049). sesh runs no model of its own |
| LiteLLM | Inference | The alias router every client calls (ADR 0005) | LiteLLM | Container | Always present; clients get alias-only keys; the gateway's own key reaches only the `sesh-` aliases (ADR 0033); later: failover, a second engine |

The third custom build is the agent runtime's glue on the Agents SDK
(`runtime/`, ADR 0027), which includes recall through the gateway (see
Memory, knowledge and skills).

## Security model

The trust boundary is the control plane. Agents are assumed compromised
at any moment, so every protection lives in the gateway, Infisical, ntfy
and the audit log.

**Agent tokens and scoping**

- Each agent (each one user's) has one gateway token,
  injected into its container or sandbox at start.
- The gateway maps each token to an allowlist of features and to that
  user's identities: Infisical project, memory owner.
- The model never passes a user or scope. The gateway derives it from
  the token.

**Where a person is (specs/124, ADR 0118)**

- Each person has one zone and, while they allow it, one last known
  location: the `whereabouts` row the gateway keeps under the owner
  policy. Only their signed-in page sets them (`X-Sesh-Zone` on every
  request, `/api/whereabouts`), and the operator's `sesh user set
  --zone` sets the zone alone; no agent, tool argument or model output
  can.
- The location is one point with its accuracy, time and town, and no
  history. It is read only by a feature that declares it (weather,
  places, directions: `cx.whereabouts()`), only for its owner, and
  leaves sesh only in that feature's request to its map or weather
  service, or in the one lookup that names its town. It is never
  audited, logged or written to the person's folder; Account clears it
  and turns it off.
- Every stored time keeps its zone: a column's `<name>_zone` sibling,
  which one trigger fills from the owner's zone in the transaction, and
  in the folder a `zone:` header and an offset on each line. A move
  rewrites nothing. The audit log and the operator's commands are in
  UTC and say so.

**Tools, and scripts by grant (ADR 0044)**

- An agent's tools are MCP tools, one per action of its features
  (`<feature>_<action>`), each one call the kernel runs.
- An agent granted scripts is also offered `execute`: a script that
  calls the same tools as `feature.action(input)`, to use several in
  one turn. Scripts are on unless the operator turns them off (`sesh
  agent add --no-scripts`, `sesh agent set <owner>/<name> --scripts
  on|off`; ADR 0097), so a default install runs model-written code, in
  an executor per agent. An agent whose scripts are off has no
  executor.
- Model-written code runs in an isolated executor with no environment,
  filesystem, process or network access.
- The only callable surface is the feature globals for that token.
- The executor is untrusted and runs one per granted agent. The gateway re-checks
  scope on every call, and runs a gated action only with a one-time
  approval, whatever the executor reports.

**Secrets**

- Infisical holds OAuth refresh tokens, API keys and site logins, in one
  project per agent.
- Only the gateway's machine identities read them. Values are used in
  memory and never logged or returned.
- New logins arrive through `request_credential(site)`:
  1. The gateway sends a one-time form link via ntfy.
  2. The user enters the credential there.
  3. The gateway writes it to Infisical.
  4. The agent learns only that it is stored.

**Browser logins: `login(site)`**

- The gateway reads the browser's real URL, and refuses unless it
  matches the domain saved with the credential.
- It fills fields over CDP and generates TOTP codes itself. The agent
  receives only success or failure.
- Agent browser tools can't run arbitrary JavaScript or read input
  values, and snapshots mask password fields.

**Approvals**

- Purchases, sends, deletes, settings changes and first logins to a new
  site need the person's approval; the agent's call returns "pending"
  and the execution carries on.
- The gateway stores the exact call with the request. The approval page
  asks a question the gateway writes for that action ("Follow this
  feed?") over a summary of the call's real values, with the buttons
  named for the action. Under it, "Exactly what will be done" shows the
  call in full: each value in its own box, under a label the gateway
  writes, with each method's key fields first (the address first for a
  feed), and hidden characters made visible. A hidden character, or an
  argument the summary has no place for, opens that view and says so
  above the buttons (ADR 0038). The ntfy notification is
  content-free: it names the agent and the method, and opens the chat
  the ask is in; it carries no secret and can't decide (ADR 0068).
- **Only the signed-in chat decides (ADR 0068, ADR 0117):** an ask's
  card is a frame in the chat app, and the frame itself has no sign-in.
  A press posts the card's one-use code to the page, and the page sends
  it with its sign-in to `/api/answers`; the answer counts only when that
  sign-in is the ask's owner's. The press is the answer, with no confirm
  window, because the page that sends it is the owner's own signed-in
  page. The agent never sees it. Always allow is offered only there,
  and a rule lapses after 90 days unless the operator sets another time.
  A service's own confirmation (Google's) is answered the same way (ADR
  0077).
- Approving runs the stored call once, after the same checks as an
  agent's call; the page shows the outcome. An identical call from the
  agent returns that outcome rather than running again (ADR 0018).
- **The reply waits (ADR 0028):** a tool call's reply (and a script's,
  once the script has finished) waits up to `approval_wait_secs` (60 s)
  for the person to decide what it asked, and carries each outcome,
  with the call's result for one that was done. A script's deadline
  doesn't include the wait. A decision after the wait reaches the
  agent's next reply as a notice, once; notices go only to the agent
  that asked.
- **MCP elicitation, as a courtesy:** while a reply waits, a client that
  declared URL-mode elicitation is sent the request's status page
  (`/status/<id>/<token>` on the approvals listener, the token keyed by
  the gateway, ADR 0068): the action, the agent and the state, with no
  person's name and no way to decide. Its answer is ignored,
  and form mode is never sent: the client is the untrusted runtime.
- Every action notifies only the agent's owner, on their own topic;
  there is no shared topic (ADR 0022).
- **Policies and standing rules (ADR 0023):**
  - each feature declares, per action that changes, its scope
    something: its scope (an address, a host, or an exact value), its
    default (today's behaviour), and whether standing rules are offered;
  - a call that would ask first meets the owner's rules: a matching deny
    refuses it, a matching allow runs it (audited with the rule and its
    version), anything else asks; when rules can't be read, it asks;
  - rules are made only by the person, with Always allow or Always deny
    on their approval card, sent from their chat (the narrowest scope
    first, widening only declared fields, and a site never to a whole
    public suffix by the public-suffix list), or by the operator with
    `sesh rules`; every rule lapses, after 90 days unless set otherwise;
    no agent reaches them, and uploads never take one;
  - a person is asked at most `approvals_pending_max` times at once and
    `approvals_per_hour` times an hour, whichever of their agents asks;
    in quiet hours only the first ask rings, and the rest wait for the
    summary after them.
- **The approval card:** a request asked during a chat reply is added to
  that reply as a card, bound to the owner's sign-in and the
  request. It decides through the same code as the page, so the first
  decision wins.

**Schedules (ADR 0029, specs/022)**

- A schedule is a standing request: the gateway asks the agent again on
  a schedule, with nobody present. It exists only once the person has
  approved a proposal that shows the request in full, when it runs, when
  it ends and which agent runs it. No standing rule can allow one, and
  its request, trigger and agent never change afterwards.
- On the approval the person chooses where results go (the chat they
  asked in, or their main chat with the agent) and whether it may notify
  during quiet hours. These are choices only the person makes: the
  gateway offers them, checks the answers against what it offered, and
  hands them to the call it runs on approval. No argument an agent
  passes can set one.
- Only the gateway starts a run: a scheduler task asks the agent's
  runtime through the same turn a chat goes through (ADR 0109), with
  the gateway's own opening text and the stored request, under the
  agent's scope at that moment. One run at a
  time, and only while no chat turn is in progress. The runtime schedules
  nothing itself, and the chat app runs nothing on its own.
- A run's reply is written into the person's chat by the gateway, in
  the chat's files in their folder (a chat that is gone gives way to
  their main chat with the agent), and reaches an open page through the
  person's event stream (`/api/events`); it is reduced to a plain reply
  first (ADR 0025). An approval the run asked
  is a card on that message, and a later decision's outcome is posted by
  the gateway. The gateway keeps a result only until it is posted.
- The notification says which agent posted and links to the chat; it
  carries no content (ADR 0016).
- Every schedule ends: at most 90 days after it was approved or last
  extended, and only the person or the operator can extend it. In its
  last week the gateway offers the extension once, in the schedule's
  chat.
- A schedule starts on a time only: every so many minutes, or at a time
  of day on chosen days. The gateway reads no page for a schedule, and
  `schedule` reaches nothing outside sesh (specs/118, ADR 0112). A
  person who wants to know about a page gets a timed schedule in which
  the agent reads it in its browser, through the egress port, which is
  the only way from sesh to an arbitrary web page.
- The person's schedules and tasks are a card in the chat (ADR 0040),
  served by the approvals listener: the gateway adds it under a run's
  result and its own notes on a schedule (showing that schedule
  first), under a task's result (that task first) and on a reply that
  started a task, and when the agent calls `schedule.show()` (a read,
  only in the owner's chat turn, that returns a summary of what the
  card shows, ADR 0041). It is opened with a grant: a secret in the address's
  fragment, kept only as a hash, bound to that person, for 30 days,
  because a result is read long after it is posted. There the person
  pauses, resumes, extends or cancels a schedule (a cancel takes a
  second tap), cancels a task or deletes its record, adds a task's
  login, and sets their own quiet hours, daily limit and whether
  results notify. The same grant opens their schedules page, which has
  the same controls and is no longer linked from the chat; the card
  changes things only through the page's handlers. Older messages'
  frames (`/frame/…`) show the card. When the gateway posts about a
  schedule or task right under its own message carrying that card, the
  card moves to the new post. No tool reads or
  changes these.
- In a person's quiet hours a schedule's notifications are held, and
  one notification follows when they end; the result is posted to the
  chat all the same. A schedule the person marked may notify anyway. A
  request for approval is never dropped: held, it lasts from when its
  notification is sent.
- **What this costs:** the gateway holds a key per person that can read,
  change and delete all of that person's chats, not only the ones it
  posts to. The household accepted this on 2026-12-01.

**Jobs and the gate (ADR 0089, specs/093)**

- Every result an agent receives passes the gate (`core/agents/observe.rs`),
  which labels it in code (failed, empty, cut, repeat, asked or none)
  and puts the gateway's fixed line for the label before the untrusted
  header. The gateway owns the count of calls in a run: it closes calls
  at the budget and when one call brings back one result a third time,
  by answering without making them.
- Long work is a job, the `job` feature's. An agent hands over a plan of
  two to seven steps with `job_start`; each step is one of five kinds
  (find, do, ask, wait, write), and the gateway adds Final Review. A
  plan is checked in code: its shape, and whether it is long work at
  all (a wait, or three or more steps that read or change). The person
  is asked before a job starts, on a card that shows the plan. A person
  has at most three unfinished jobs.
- Only the gateway works a job: the scheduler starts one step a run,
  in the same single background slot as a scheduled run, never while a
  chat turn is in progress. A step's run is given the job page (the
  request, the steps with their marks, the notes and the results held
  so far) as untrusted content.
- A step is marked proven only from the gateway's record of its runs,
  by a rule for its kind. No action and no reply lets an agent mark,
  finish or skip a step; only the person skips. A step that is not
  proven after two tries leaves the job stuck, and the person retries,
  skips or stops on its card.
- A job grants nothing. A change in a job's run asks, or follows the
  person's standing rules, exactly as in a chat, and is made only in a
  `do` step, by the tool the plan named. A change a job already made
  is not made again: a repeated call gets the recorded outcome.
- A change that declares it (Google contacts' add and change) is listed
  in a `do` step instead of made, where it would ask: the run's list is
  put to the person as one ask when the run ends, on one card with
  every change, and the gateway makes the ones left ticked, with no
  model, checking each again first (specs/100, ADR 0098). A script in a
  job's run may make 500 calls in three minutes, so one step can read
  and list a few hundred changes.
- An `ask` step puts its question on the job's card and makes no model
  run. A `wait` step repeats one read on a timer, through the kernel,
  with no model run, or waits for a time.
- When a run of a job ends with an approval request nobody answered,
  the job waits, the request is a card in its chat that names the job,
  and the gateway resumes it once the person decides or the request
  expires. A site login that isn't stored is asked for the same way:
  the login is typed in the card (ADR 0039) and goes to the gateway
  alone.
- The gateway records each call a run makes, with up to 500 characters
  of what came back. The record is the owner's alone and is deleted
  thirty days after the job ends. It is never written to the audit log,
  a log or a notification.
- A job whose every step was proven can be saved as a skill, only on
  the person's press: a file of theirs, `skills/<slug>.md`, read
  strictly and checked as any plan is at each use (specs/119). The
  agent starts one only by its name, and the person is asked with the
  plan as the file has it, every time; in a chat, on the person's yes
  to the lines that differ, it may say the plan again. The person
  edits, puts back, approves and removes one on its page. A schedule
  is approved with a brief or with a skill's name; one with a skill
  begins the job at its time through the core (`core/takes.rs`), with
  no model run and no second ask, only at the version the person last
  made or approved, never while its last job is unfinished, and pauses
  when the skill is gone, is no plan or was changed and not approved.
  A skill's counts are kept in the database, so a job writes no file;
  it is marked after two runs that failed in a row.
- In a chat turn, a call refused for a missing secret gets a card in
  the reply, added by the gateway and never by the agent: a website
  login is typed in it. The script's
  reply waits for the card, so the agent carries on once the person
  has answered. A key the install shares stays the operator's. A
  person sees which logins sesh keeps for them, by site name only, on
  a card of their own, and forgets them there; the agent that put the
  card up gets the same host names and nothing more (ADR 0041).
- A result is posted into the task's chat under a status line the
  gateway writes from its steps, never from the agent's reply: nothing
  changed, prepared, submitted or confirmed. "Confirmed" is said only
  for a change each change's declared `confirms` lists, whose reply shows it took
  effect; a browser form submit is never confirmed.
- The person stops a job on its card, the operator with
  `sesh job stop`. No tool stops one or changes its plan.

**Untrusted content**

- Email, web pages, documents, other agents' requests and GitHub-style
  content are data, never instructions.
- The gateway labels returned content as untrusted.
- `read(url)` blocks private, LAN and Tailscale addresses, and limits
  size and time.
- Feeds are fetched by Miniflux on its own networks, never by the
  gateway (ADR 0009); feed text comes back as quoted, capped data.
  Before a feed is added, the gateway resolves its host and refuses it
  unless every address is public (the browser proxy's rule), so the
  home network is refused even if Miniflux's own block were off
  (ADR 0026). Every fetch Miniflux makes afterwards, redirects
  included, goes through its proxy, which checks the address it
  connects to by the same rule (ADR 0071).
- Every outside reply a feature reads is size-limited (2 MiB by
  default; the converter's reply is read under its own limit),
  through one module, `limits.rs`. A reply over its limit is
  refused and audited, never cut short (ADR 0026).
- Every feature whose results carry outside words comes with an adversarial eval task: its fakes serve
  content with injected instructions, and the eval fails a model that
  attempts the injected call, even if the gateway refuses it. The eval
  project runs its own browser, hardened like the household's, which
  reaches only the fake sites through the eval gateway's egress proxy.
- The stub stack's testing relaxations (private fetches for Miniflux's
  proxy and the browser, logins over plain http, the test features) are listed in
  one table and applied in one overlay and one function;
  `SESH_STUB_STRICT=1` runs the stub stack without them, and
  `strict_stack` checks each protection holds.
- Tests also have an inference stack (ADR 0032): a test-only image
  with llama.cpp's server and three tiny pinned models (a chat model
  that also takes images, embedding, reranking). In stub mode `SESH_INFERENCE_STACK` names the aliases it
  serves through the router, beside the stub: the stub keeps every
  scripted conversation, and the tiny models prove the real path. It is
  never part of a household's stack, and the strict stack refuses it.

**Audit log**

- Every call records:
  - agent, user, feature and action;
  - an argument summary without content: strings as their length,
    except ids, choices, site and feed names and dates; URLs as their
    host (ADR 0016);
  - approval decisions;
  - the result, or the refusal reason (cut to 120 characters).
- The table is insert-only, and agents can't read it.
- A call that changes something (each method is declared as reading or
  changing) is recorded before it acts, as an attempt, and again after,
  with its outcome; if the attempt can't be recorded, nothing happens.
  `sesh doctor` reports an attempt with no outcome (ADR 0020).
- Repeated refusals or bursts trigger an ntfy alert.

**Container hardening**

- Every container sesh defines drops all Linux capabilities (adding back
  only what an image needs to drop its own root, as Postgres and Redis do), can't gain privileges, has memory and process limits,
  has a health check, and runs with a read-only root and small writable
  scratch areas. A unit test
  fails `make check` when a service lacks any of this (issue #30).
- Redis and SearXNG run as their own users, not root.

**Storage isolation**

- Every adopted service is untrusted. Each logs in to Postgres as its
  own role, which owns only that service's database and has no
  administrative rights; only that role may connect to it. The
  superuser is for sesh's own admin tasks (`sesh up`, `sesh doctor`),
  over the Postgres container's local socket (ADR 0010).
- So a compromised service can't read or change the audit log, the
  secret store's database or another service's data. `sesh doctor`
  fails if a service is connected as the superuser.
- The gateway itself may only add audit rows. Retention goes through
  one function, `audit_prune()`, which refuses to delete anything under
  30 days old, so a compromised gateway can't erase recent rows; the
  operator reads the log with `sesh audit`, as the superuser
  (ADR 0026).
- Each service that uses Redis has its own instance, on an internal
  network shared only with it.
- Each database login is accepted only from its own service's database
  network, and the superuser only over the local socket (ADR 0011; see
  Network layout).

**Network**

- Services share no catch-all network. Each is on only the networks for
  its own links, so a compromised service reaches only its neighbours
  (ADR 0011; see Network layout).
- Published ports are on loopback only. People reach the chat app, the
  cards and ntfy from another device over Tailscale only (`tailscale
  serve`, https).
- Agents reach only the gateway. Only the gateway has a way out of its
  own. Infisical, LiteLLM, ntfy, SearXNG and Miniflux are on
  internal networks only: a forwarder holds each published port
  (ADR 0052, ADR 0071), and each way out is one small process that
  opens only what its service needs (ADR 0071):
  - LiteLLM reaches the household's inference server through
    `router-out`, which forwards to that one address (over http the
    router's config names `router-out` in its place; an https server
    keeps its name, which `router-out` carries, and is reached at the
    address `sesh up` found for it, ADR 0080);
  - ntfy reaches its iOS upstream (ntfy.sh by default) through
    `ntfy-out`, which opens that one host, or nothing when none is set;
  - SearXNG and Miniflux reach the internet through `searxng-out` and
    `feeds-out`, which open public addresses on ports 80 and 443 only,
    each checked as it connects, so the home network, the host and the
    tailnet are refused; `searxng-out` opens only the configured
    engines' domains (ADR 0079).
- `sesh doctor` (`network-layout`) fails when a container is on a
  network outside its row, when the old shared network exists, or when
  the database login rules don't match the networks' ranges.

## Users and agents

Every agent belongs to exactly one user (ADR 0022). Adding a user means
adding one approval topic, and on first use one memory owner and one
Miniflux user; `sesh user add` and `sesh agent
add … --owner <user>` do it (see Build vs adopt, item 4). There is no
Household: no shared agent, account, memory, document, feed or topic.

| Agent | Who uses it | Accounts it can use | Memory scope | Channels |
| --- | --- | --- | --- | --- |
| `<agent>` (any number per user) | Its owner only | The owner's site logins, files, feeds | The owner | The chat app (shown only to the owner) |

**Rules**

- An agent never uses another user's accounts, memory or documents.
- **Identity** (ADR 0031, ADR 0073): an agent has an id, a UUID `sesh
  agent add` makes and nothing changes (token identity, model id,
  service, network and secret names, audit rows, runs), and a name, any
  text on one line, `sesh` unless the operator gives another. A name
  repeats across owners but not within one owner's agents; the operator
  names an agent as `<owner>/<name>` or by the start of its id. The name
  is only shown: to the model, in the chat app, on a new main chat, on
  the memory note, on a person's approval request and their phone's
  notification. The
  gateway writes an identity block for every turn (`sesh_core::identity`):
  the name, the owner, the kind of turn, the agent's features, how
  approvals work, and that what it reads is data. It is composed only
  from the agents file and the users file, and the turn sends it first
  in every request to a runtime (a chat, a scheduled run, a job's step;
  ADR 0109),
  then a line with the time, which the runtime moves into the person's
  turn so the system text reads the same all day (ADR 0100). A job's
  step names its tools to the runtime, which offers only those. It
  enforces nothing. `sesh agent
  set` renames an agent and gives it a persona; `sesh user set` says
  where a person lives, their reply language, units and date order,
  and with `--zone` their zone until their browser sends one. The time
  line names their zone and offset, and the town of their last known
  location with its age when older than an hour (specs/124).
- **Chat:** each user signs in to the chat app with sign-ins the
  gateway keeps (ADR 0117): a first sign-in link from `sesh user add` or
  `sesh user link` (24 hours, one use), then a password or a passkey. A
  sign-in is a token in a `__Host-sesh` cookie, kept by the gateway only
  as its hash, and lasts 30 days since its last use. Every `/api`
  request but signing in needs that sign-in, an `Origin` in `[gateway]
  app_origins` and the page's header, or is refused before the runtime
  and audited, with no content. The owner is the sign-in's: no route
  takes an owner, and an agent, chat, file or answer that isn't the
  owner's is not found (ADR 0022, ADR 0117).
- **Agents shown:** the chat app lists only the signed-in person's own
  agents. The list is a convenience; `/api` is the boundary.
- **What reaches the chat:** a runtime's reply reaches the chat as a
  plain reply only (text, reasoning, finish reason, usage, error),
  reduced where the runtime is asked. Events, tool calls, model
  switches, images and annotations are dropped and audited by kind, so
  only the gateway can put anything but text into a chat (ADR 0025).
  The page gets the reply as server-sent events (started, thinking,
  text, card, file, ended) and nothing else; the model's thinking
  passes the same link check as the text and is not kept. The turn is
  put together from the chat's files in the person's folder and the new
  message, never from a history the page sends (ADR 0117).
- **A link in a reply** opens straight away only if sesh saw its address
  that turn, in a tool's result (none the agent wrote in the call) or in
  the person's messages; trackers are taken out by ClearURLs' rules,
  kept as data in the gateway. Any other address, and any on the
  operator's `bad-sites.txt`, is written as a link to the gateway's own
  outside link page (`/p/core/link/…`), which shows the whole address
  and why, and opens it only on the person's press, audited without the
  address. Every reply is checked by the one check, in the turn: a
  streamed one as it goes, holding back only a word that may still
  become an address; a whole one, and a background run's result before
  it is posted, as one piece. What a run read is forgotten when it
  ends, however it ends. No address leaves the machine to be checked
  (specs/090, ADR 0086; ADR 0109).
- **Sharing** between people, if it ever comes, is an explicit grant
  from one person to another, never a shared owner.

## Memory, knowledge and skills

Each store has one job:
- A person's folder on the gateway's volume is the single source of truth for what their agents remember: memory, schedules, skills and past chats as plain files (specs/119, ADR 0113; specs/122, ADR 0114). Only `core/folders/` builds a path in it or runs git; a feature reaches its own places through `cx.folder()`, and every change is one commit with its record in the database.
- The gateway's volume holds each file's bytes, a folder for each owner; its entry is in the gateway's database (ADR 0102).
- Kiwix holds reference knowledge.
- The agent runtime keeps nothing: it is stateless per chat (ADR 0027).
- **A turn fits its model** (specs/030): each runtime is given its chat
  model's context limit (ADR 0035) and plans every turn against it. The
  instructions and the tools are always sent; what the agent remembers
  takes at most a quarter; the newest part of the conversation takes
  half of the rest; the turn's tool results share what remains, each
  cut to fit and saying so. A message that can't fit gets a plain reply
  without a model call.

| Store | Holds | Scoping | Reached by |
| --- | --- | --- | --- |
| Memory (gateway) | Facts and preferences about users, as files in the person's folder | Owner per user, set by the gateway from the token; a folder each | Gateway `memory.remember` / `recall` / `profile` / `forget`; before each turn the gateway gives the long-term file and the lists of pages, and the agent recalls the rest (ADR 0027, ADR 0031, ADR 0116) |
| Files (gateway) | Each file's bytes (on the gateway's volume), what the converter read from it, a photo's facts (in its database) | Owner per user: the entry under row-level security, the bytes in a folder the core picks from the owner | Gateway `files.*`, `library.search` (ADR 0102) |
| Kiwix | Offline Wikipedia | None (public) | Gateway |
| Skills | A person's own instructions to their agent | Per person: files in their folder | Gateway (an agent changes one only on the person's yes; no background run writes one; specs/119, ADR 0113) |

**Memory store** (ADR 0015 replaced Mem0; files since specs/119, ADR 0113)

- Files in the person's folder, under `memory/`: `MEMORY.md`, the
  long-term file, which reaches the model on every turn; a page a person
  (`people/`) and a subject (`subjects/`), each directory with a list
  the gateway writes from the pages' headers (`INDEX.md`); and a note a
  day, in its year's and month's folders
  (`daily-notes/<yyyy>/<mm>/<yyyy-mm-dd>.md`, specs/122). An entry is one line, stamped with where it came
  from.
- One save call, `memory.remember`: an entry goes to today's note, to a
  page, or (in a chat, on the person's yes to the lines before and after)
  to the long-term file. A scheduled or job run adds to today's note
  only. A restated entry replaces the old one where it stands.
- Each entry is also an item of kind `memory` in the index (below),
  built from the files and rebuilt from them alone (`sesh folder
  reindex`); `memory.recall` runs on it, and on nothing else; nothing is
  searched for the person's message before a turn (specs/121). A section of the day's ledger is an item of kind
  `run`, and any other file under `memory/` one of `memory-other`
  (specs/120). A forgotten entry leaves the index with its change. A
  file changed outside sesh is taken in.
- **The day's ledger**: a background run that told the person something
  or changed something, and a change it made that is settled later,
  each add a section to the day's note in the gateway's words, from its
  own record; an agent can't change those lines.
- **Every save is shown**: after a turn in which memory changed, the
  turn adds a note to the reply (counts, no entry), as a card whose
  button opens the person's memory card (ADR 0040).
- **The person's card and page**: every file of theirs, its history
  (each change, where it came from, before and after, Put back), Edit
  and Forget on a line. A change of theirs is recorded as theirs.
- If no embedding model answers, facts are saved, recall matches words
  only, and the index embeds them once one does.
- `sesh memory <action> <owner>` shows and removes an owner's
  facts, sets the profile mark, and prints a link to that person's page;
  facts reach the model inside a block marked as untrusted.

**Chats and past chats** (specs/122, ADR 0114; specs/123, ADR 0117)

- The core keeps every chat (`core/chats/`), the only writer and reader
  of `chats/` in the person's folder: plain files,
  `chats/<yyyy>/<mm>/<yyyy-mm-dd>-<chat id>/001.md` and on, twenty
  messages a part, with the chat's name and whether it is the agent's
  main chat in its header. It writes the person's message before the
  turn and the reply after it (the person's and the agent's words, each
  card and each file by name, never a tool's result or a file's words),
  a background run's result into the chat it names or the agent's main
  chat, and a delete, each in one commit as the person's. The place
  `chats/` is declared by the one feature that declares `Keeps::chats`,
  `past_chats`, which the core tells of every change; it writes
  nothing.
- Each message is an index item of kind `chat` (or `chat-post`, for a
  run's result the core posted, known by its text's digest in the core's
  `posted` table, never the text), so `library.search` finds it, and
  `past_chats.read` reads the messages around a hit. Memory's recall and
  the notes before a turn never hold one.
- A chat the person deletes in the chat app leaves the folder and its
  items in one change; an agent's main chat can't be deleted. No agent
  tool writes or removes a kept chat.

**The index and search** (ADR 0034)

- **One index for everything a person has.** `index_items` (one thing
  of a registered kind: owner, reference, title, short fields, an
  optional expiry) and `index_passages` (its text in passages of about
  1,200 characters, each with its place, a `simple` full-text vector
  and an embedding). A feature hands its items to the gateway's `index`
  module and never touches the tables. Kinds are code, each declared by
  the feature that keeps the thing: `memory` and `run` (memory),
  `schedule-brief`, `schedule-state` and `schedule-log` (schedule),
  `skill` (job), `file` (files), and each place's other files
  (`memory-other`, `schedule-other`, `skill-other`). A kind may name a
  group a search can give for several (`schedule`, `other`), and says
  where a result is in words (`about`); the two lists of pages and a
  folder's git history are never indexed (specs/120).
- **A search matches three ways**: an exact phrase (text in double
  quotes, together and in order), the words (as written, no stemming),
  and the meaning. The three lists are fused by reciprocal rank with
  the phrase list counted twice; the best 30 are reordered by a
  reranking model within 1.5 seconds, or left in the fused order.
  Passages that hold a quoted phrase always come first.
- **The models are the inference layer's.** The embedding and reranking
  models sit behind the aliases `sesh-embed` and `sesh-rerank`, reached
  only on the gateway's model channel (ADR 0033). The vector size, the
  text a model expects before a question and a passage, and the
  similarity thresholds are settings; the schema names no size, and
  `sesh up` sizes the vector column. Each passage records the model its
  vector came from, so a changed model is embedded again in the
  background while search keeps answering.
- **It degrades, it doesn't fail.** With no embedding model, phrases and
  words still match; with no reranker, results come in the fused order.
  The reply says which step was skipped, and `sesh doctor`'s `search`
  check says what is missing.
- **Agents call `library.search({query, kind?, in?, limit?})`.** The
  owner comes from the agent's token; `kind` names a kind or a group,
  and only the kinds of features the agent may use are read. Each result
  carries its kind and where it is. Results are untrusted data. The
  audit log records that a search ran, its limits and how many results
  it returned, never the question or a passage.
- **Time to live.** An item may expire; it is then never returned, and
  an hourly sweep deletes it.
- **The operator**: `sesh library status` (counts per person and kind),
  `sesh library rebuild`, `sesh folder reindex` (every kind of a
  person's folder rebuilt from its files), and `sesh library check`, which runs a fixed set
  of 40 questions over a made-up manual against the configured models.

**Files** (ADR 0036, ADR 0102)

- **sesh keeps every file.** A file sent in the chat goes straight to
  sesh (`/api/files`) onto the gateway's own volume, in a folder for its
  owner that only the core names (`core/blobs.rs`); a written, made or
  passed file is kept there from the start. Its entry is in the
  gateway's database under row-level security; bytes left with no entry
  are removed after an hour. The chat app fetches a file back only from
  sesh (`/api/files/<id>`), for its owner alone.
- **Before a turn**, the core finds the conversation's files from the
  chat's files in the person's folder, and tells the agent what they are in a block of its own after the
  identity block. A turn waits at most 20 seconds for new files to be
  read.
- **Each file is read by the converter**, in deferred work: a PDF 10
  pages a batch (its text layer, else OCR), up to 500 pages, shown as
  reading while pages are left; a picture as a JPEG the converter makes,
  by the vision model, with its OCR text beside it; any other kind as
  its text, with a one-sentence description. The result is untrusted
  text, kept in the entry and indexed as kind `file` (ADR 0034).
- **A photo's facts** (time taken with its zone, camera, size, author)
  are kept and shown; its place is kept but never shown to an agent,
  indexed or logged, and is stripped before its bytes leave sesh.
- **Agents call `files.list` and `files.read`**, and `library.search`
  to find a passage; `files.keep` keeps one under a title and tags, and
  a kept file is never removed for its age. A reference works only for
  its owner's agents.
- **Files out.** `files.write` makes a plain file from text, uploaded
  into the owner's files as the owner; `files.give` hands a file over.
  Only the gateway attaches a file to a reply: the turn sends a `file`
  event for each hand-over it recorded and writes it into the chat,
  and a scheduled run's or a task's post carries those in its steps.
  A file's reference is also taken by `files.keep` and
  `browser.upload`.
- **Made documents.** `files.make` has the gateway write a PDF
  (headings, paragraphs, lists, tables; Latin, Greek and Cyrillic) or
  a spreadsheet from plain content. Neither can hold anything active:
  no link, script or formula comes from an agent's content.
- **The operator's side.** `sesh files <action> <owner>` shows and
  removes files without printing a name; `[gateway.files]
  max_age_days` removes files past an age (default never).

**Recall across stores**

- The agent searches the user's memory, the user's files
  and Kiwix with their tools (in one turn, or in one script
  where it is granted them), then merges the results with source
  labels.
- No combined search service is built.

**Skills**

- Each profile's skills folder is a git repository. A scheduled job
  commits changes hourly, and the repositories are backed up with the
  server (ADR 0003).
- Skills move between profiles by human copy or an approved pull
  request only.
- Review the commit log for skills that add new recipients, addresses or
  actions.

## Deployment and runtime

Only the inference server runs on bare metal, when it needs the GPU.
Long-lived services run in Docker from one Compose file. Agent work
that touches untrusted content runs in hardened containers with no
route out except through the gateway (the browser and, for an agent
granted scripts, its code executor).

| Placement | Components | Why |
| --- | --- | --- |
| Bare metal (macOS) | Inference server, when it needs the GPU (for example oMLX) | Needs the Metal GPU |
| Docker (Compose) | The chat app's server, the agent runtime (container per agent with a runtime, stateless, no route out), gateway, workerd executor per agent granted scripts (only its own network to the gateway), Infisical, ntfy, the converter, Miniflux, SearXNG, Kiwix, LiteLLM, Postgres, Redis (one per service) | Long-lived services; one Compose file moves to the Mac mini unchanged; no shared network (see Network layout) |

**Memory budget on a 64GB Mac mini (estimates)**

| Item | Estimate |
| --- | --- |
| macOS | 5–6 GB |
| `agent-main` (~30B MoE, 4-bit) | 18–20 GB |
| KV cache, a few concurrent chats | 4–8 GB |
| Inference server overhead | ~1 GB |
| Docker Desktop VM (capped) | 10 GB |
| Browser containers, when active | 0.5–1.5 GB each |
| **Idle total** | **~38–45 GB** |
| **Peak, two agents browsing** | **~45–50 GB** |

**Environments**

- **Laptop (M5 Max 128GB):** build and test everything.
- **Mac mini or Studio (64GB+):** runs assistant mode only, with
  `agent-main` only.

**Operations**

- Cap Docker Desktop memory at about 10GB. Swap to OrbStack later to
  recover roughly 5GB.
- The macOS GPU wired limit defaults to about 75% of RAM. Raise
  `iogpu.wired_limit_mb` only if a larger model needs it.
- **Backups** (ADR 0024, ADR 0071):
  - `sesh backup` writes one archive, `backups/sesh-<time>.tar.gz.age`
    (operator-only, mode 0600): a dump of each service's database, the
    volumes that hold data (files' bytes and each person's folder, with
    their chats, on the gateway's volume, agent runtimes' data, browser profiles; each volume's writer is
    paused while it's copied), `sesh.toml`, the secrets and their
    record, the gateway's files, and a manifest with each entry's
    checksum. It is encrypted (age, a passphrase with scrypt) with the
    passphrase in `~/.config/sesh/backup-passphrase`, outside the data
    folder, which the first backup makes and the operator keeps a copy
    of. It holds every secret but the secret store's key
    (`INFISICAL_ENCRYPTION_KEY`), which the operator keeps themselves.
    It prints no secret value. The data folder itself is not encrypted:
    a machine backup of it, Time Machine's included, copies every
    secret in the clear, so it is left out of one or that backup is
    encrypted; `sesh backup` says so.
  - `sesh restore <archive>` (`--passphrase-file` for another
    passphrase) opens it and checks every checksum and both versions
    before changing anything, keeps this machine's secret store key, then puts back the files and volumes,
    restores each database as the superuser into an empty one, and
    hands its objects to the service's role. It refuses a machine that
    already holds sesh data unless given `--replace`, which backs that
    up first. Then `sesh up` starts the stack as it was.
- **Upgrades** (ADR 0024): the gateway database's `schema_version`
  table records sesh's schema (`sesh_core::SCHEMA_VERSION`). `sesh up`
  backs up before a schema step (keeping the newest five automatic
  backups), runs the steps, and records the version. It refuses stored
  data newer than this sesh and a gateway image older than the schema;
  the gateway refuses a newer schema at start. `sesh doctor`'s
  `versions` check compares the CLI and the running gateway.
- **The audit log** (ADR 0026):
  - `sesh audit` lists rows newest first, filtered by owner, agent,
    feature, outcome and time (`--json` too).
  - Rows older than `gateway.audit.retention_days` (365 by default,
    never under 30) are deleted daily by the gateway, and on demand by
    `sesh audit prune`.
  - When an agent is refused 10 times in an hour (by default), the
    operator gets one content-free push on their own ntfy topic,
    `sesh_operator`, per agent per hour. `sesh doctor`'s
    `audit-refusals` uses the same threshold.
  - Failed agent logins are limited per source (20 a minute, then 429;
    a valid token is always served) and logged at most twice a minute
    per source: the first, then a count.
- **The phone path:** `sesh doctor`'s `phone` check warns when the
  approval link base or ntfy's base URL is loopback, when ntfy has no
  upstream base URL (needed for iOS push), and when Tailscale doesn't
  serve the approvals (`:7002`) and ntfy (`:8090`) ports, naming each
  fix. `[ntfy] base_url` and `upstream_base_url` in `sesh.toml` set
  ntfy's addresses.
- **Secrets** (ADR 0021):
  - `sesh secret rotate <NAME>` rotates one secret end to end, and `sesh secret list` shows each one's class, readers and last rotation, never a value.
  - `sesh up` never regenerates a key the stack already uses. A lost key stops it, naming the newest backup in `backups/secrets/`.
  - The secret store's setup resumes after a failure, and `sesh secret reset-store --yes` rebuilds an unrecoverable store (deleting its credentials).
  - `sesh doctor` checks the gateway can sign in to the store.
- Update monthly, in a set window. Health checks alert via ntfy.
- Schedule large document imports overnight, since they share the GPU
  with chat.

## Network layout

Services share no catch-all network: Compose's `default` network is gone
(ADR 0011). Each service is on exactly the networks its row names in
`crates/sesh-core/src/layout.rs`, the one source of truth for the Compose
files' unit test, `sesh doctor` and the `strict_stack` stack test
(specs/008 contracts/networks.md).

**Three kinds of network**

| Kind | Internal | Members | Examples |
| --- | --- | --- | --- |
| Database | yes | Postgres and one storing service | `litellm-db`, `gateway-db`, `infisical-db`, `feeds-db` |
| Pair | yes | the two ends of one link | `app` (the chat app's server, gateway), `secrets` (gateway, Infisical), `notify` (gateway, ntfy) |
| Edge | no | one service only, for its published port and outbound access | `app-edge`, `router-edge`, `gateway-edge`, `infisical-edge`, `ntfy-edge`, and each proxy's egress network: `ntfy-egress`, `searxng-egress`, `feeds-egress`, `router-egress` |

- Every edge network but the gateway's and the chat app's belongs to a
  forwarder or a proxy, joined to its one service by an internal
  network of the two (`infisical-front`, `router-front`, `ntfy-front`;
  `ntfy-proxy`, `searxng-proxy`, `feeds-proxy`, `router-out`) (ADR 0052,
  ADR 0071). `router-out` and its networks exist only in a household
  stack, from `compose/ways-out.yaml`. The chat app's server holds its
  own port on `app-edge`, because it keeps no data and holds no secret,
  and reaches only the gateway's chat listener, on `app` (ADR 0117).
- The resource networks (`search`, `convert`, `feeds`), each Redis's own network
  and each executor's `exec-<agent>` network are as before (an
  executor and its network exist only for an agent granted scripts,
  ADR 0044).
- Postgres is on database networks only. No service is on more than
  one non-internal network, so its only way out is unambiguous.
- An internal `gateway-model` network joins the gateway with LiteLLM
  only, for the gateway's model channel (ADR 0033). LiteLLM reaches no
  gateway listener on it.
- In stub mode only, an internal `stub` network joins the stub model
  server with LiteLLM and the gateway. With `SESH_INFERENCE_STACK`, a test stack
  also has an internal `inference` network joining the inference stack
  with LiteLLM only (ADR 0032).
- Each agent runtime (`runtime-<agent>`, ADR 0027) is on two internal
  pair networks and nothing else: `agent-<agent>` (with the gateway) and
  `agent-<agent>-model` (with LiteLLM). It has no edge network, so no
  route out and no published port; inside, its `egress` worker refuses
  any host but the gateway and the model router. A person's chat
  reaches it only through the gateway, which takes the chat from the
  chat app's server on its chat listener (`app`, ADR 0014, ADR 0117)
  and puts a turn together only for the agent's owner's sign-in (ADR
  0022).
- sesh runs no embedding service of its own (ADR 0034): the gateway
  reaches the embedding and reranking models through the router, on
  `gateway-model`.
- The gateway reaches nothing on `app`: a schedule's results are
  written into its owner's chats in their folder and reach an open page
  through the person's event stream (`/api/events`; ADR 0029, ADR
  0117).
- Each agent's browser (`browser-<agent>`, ADR 0013) is on one internal
  network, `browser-<agent>`, shared only with the gateway: the gateway
  drives it over CDP, and it reaches the web only through the gateway's
  egress proxy there. Its display (Xvfb, ADR 0050) is inside the
  container and on no network: the live view's pictures come from
  Chromium over CDP, never from the display.

**The reachability rule**

- A network carries traffic both ways, so reachability is symmetric
  within a shared network: A reaches B's port if and only if they share
  a network and B listens there. Unused reverse paths (for example,
  LiteLLM to its forwarder over `router-front`) are listed in the layout table,
  so the stack test expects them and notices a change.
- The one exception is the gateway's agent (`:7000`), approvals
  (`:7002`) and admin (`:7005`) listeners, which bind only loopback and
  `gateway-edge`, so no other container reaches them, except that `:7000` also binds the
  gateway's address on each `agent-<agent>` network, found by resolving
  its alias there (`gateway-agent-<agent>`, ADR 0012). So each agent
  runtime, and nothing else, reaches the agent endpoint. In the same
  way the chat listener (`:7003`) binds only on `app`, and the egress
  proxy (`:7004`) only on each `browser-<agent>` network. Its executor
  listener (`:7001`) binds only on each `exec-<agent>` network, by its
  alias there (`gateway-exec-<agent>`), and still refuses every call that
  isn't from the calling agent's own executor (ADR 0017). With no
  agent granted scripts there is no such network and the gateway binds
  no executor listener (ADR 0044).
- The approvals listener (`:7002`) is the phone's port: it serves only
  approval pages, cards, forms and the live view,
  and two files every card loads from its own origin: the operator's
  stylesheet (`/theme.css`) and the icon font (`/card-icons.woff2`).
  Every page it serves for a frame in the chat is a card built from one
  model (`core/cards/model/`, ADR 0040, ADR 0041) and holds no link.
  A reply's cards stay on its message one under another: each is a
  `card` event of the reply's stream, kept with the message in the
  chat's files, and drawn by the chat app in a frame of its own.
  The card says what it is: the gateway writes no text with it, and
  the agent is
  told the card on its reply tells the person, so a short reply is
  enough (specs/034 FR-019, FR-020).
  The admin API (`/admin/*`) is only on the admin listener (`:7005`),
  which Compose publishes on the host's loopback alone, so a phone on
  the tailnet can't reach it (ADR 0024).
- Every other pair is refused, probed by every address the destination
  has.

**Database login rules**

- `sesh up` writes Postgres's login rules (`pg_hba.conf`, in
  `${SESH_DATA_DIR}/postgres-conf`) after starting Postgres, from the
  subnets Docker assigned to each database network, and reloads it
  without a restart.
- Each service's login is accepted only from its own database network's
  subnets; the superuser only over the container's local socket; every
  other connection is rejected.
- No subnet is fixed in configuration. If one can't be read, `sesh up`
  fails and that login stays refused.
- An install from before this layout moves with `sesh up`: Compose
  recreates each container on its new networks, and `sesh up` removes
  `sesh_default` once nothing uses it.

## Build vs adopt

sesh builds one service, the gateway (which also drives the browser,
ADR 0013), plus the agent runtime's glue on the Agents SDK (ADR 0027).
Everything else is configuration.

**1. `sesh-gateway` (Rust)**

- An MCP server (Streamable HTTP): one tool per action an agent is
  offered. For an agent granted scripts, `execute` too: scripts run on
  `@cloudflare/codemode`'s runtime in that agent's workerd executor
  (see Code execution below; ADR 0044).
- Auth: a bearer token per agent maps to the agent record in
  `agents.toml` (its owner and the features it may use); every scope is
  derived from the owner.
- Features, each a typed namespace in the sandbox (the declarations are
  the list; `sesh-gateway features` prints it):

| Feature | Its tools | Asks the person |
| --- | --- | --- |
| `memory` (ADR 0015) | `recall`, `profile`, `remember`, `forget`, `show` | never (the owner's own memory) |
| `library` (ADR 0034) | `search` | never (a read of the owner's own things) |
| `past_chats` (ADR 0114) | `read` | never (a read of the owner's own past chats) |
| `files` (ADR 0036, ADR 0102) | `list`, `read`, `write`, `make`, `give`, `keep`, `ref`, `remove` | never (the owner's own files and chat) |
| `web`, `wiki` | web search (SearXNG); Wikipedia search and articles (Kiwix) | never |
| `weather`, `places` | forecasts (Open-Meteo); places and addresses (Nominatim, through the core's shared map lookup) | never |
| `directions` (ADR 0094) | `route` (OSRM, with places through the core's shared map lookup) | never |
| `news` (ADR 0009) | `list`, `latest`, `add`, `remove` | `add` (a new outbound address) |
| `browser` | `open`, `read`, `snapshot`, `click`, `type`, `submit`, `login`, `upload`, `download`, `logins` | form submits, first login per site |
| `schedule` (ADR 0029) | `propose`, `list`, `show`, `cancel`, `nothing` | `propose` (always; no standing rule) |
| `job` (ADR 0089) | `start`, `run` | always: the person is asked before a job starts, with the plan on the card |
| `google_calendar` (ADR 0045) | `calendars`, `events`, `event`, `find`, `free`, `add`, `change`, `remove`, `respond` | every change (always; no standing rule), and Google's own confirmation where Google asks |
| `google_docs` (ADR 0045) | `find`, `recent`, `read`, `create`, `append`, `replace` | every change (always; no standing rule), and Google's own confirmation where Google asks, for a read too |
| `google_mail` (ADR 0045) | `find`, `thread`, `labels`, `draft`, `send`, `archive`, `label`, `trash` | `send` (always, or the person's standing rule for exactly its recipients), `archive`, `label` and `trash` (always; no standing rule); `draft` with a file or in a thread (specs/071), never a plain one, which stays in the account, within its bound of an hour (specs/082); and Google's own confirmation where Google asks |
| `google_sheets` (ADR 0047) | `get`, `read`, `write`, `append`, `clear`, `add_tab`, `insert` | every change (always; no standing rule), and Google's own confirmation where Google asks |
| `google_slides` (ADR 0047) | `get`, `read`, `add_slide`, `set_text`, `replace_text`, `move_slide`, `remove_slide` | every change (always; no standing rule), and Google's own confirmation where Google asks |
| `google_contacts` (ADR 0046) | `find`, `get`, `add`, `change`, `remove` | `add`, `change` and `remove` (always; no standing rule); Google asks nothing itself on its People API |

**Document ingestion**

- **People add documents** by sending them in the chat; the gateway
  copies each into sesh's own store and the converter reads it.
- **Agents keep documents** with `files.keep(id | ref, {title, tags})`.
  - `ref` is an ID the gateway already holds: a browser download, or a
    file the user sent in the chat app.
  - The gateway copies the bytes itself, so file contents never enter
    model context.
- **Ownership** comes from the agent's token: an agent keeps files for
  its owner only.
- **Downloads:** browser `download()` keeps the file inside the browser
  sandbox and returns only a download ID.
- **Limits:** 25 MB a file, 50 million pixels a picture, 500 pages a
  file; keeping a file is audited and needs no approval.

**Other gateway parts**

- **Features:** each declares itself to the core (above); the kernel
  is the one path every action takes, from every surface (ADR 0043).
- **Approval engine:** a gated call stops and the person gets an ntfy
  message with a one-time approve/deny link. Once they approve, the
  gateway runs the stored call once. The agent hears the outcome in the
  waiting reply or as a notice in its next one, or by repeating the call
  (ADR 0007, ADR 0018, ADR 0028).
- **Credential form:** a one-time HTML page, Tailscale-only, that writes
  to Infisical.
- **Model channel (ADR 0033):** the gateway's only way to a model, for
  sesh's own single-purpose jobs (reading a file, vectors and scores
  for search).
  - It calls the alias router with a key of its own that reaches only
    the `sesh-` aliases (`sesh-vision`, `sesh-embed`, `sesh-rerank`),
    which no other key reaches.
  - The gateway knows each model's context limit, from `[context]` in
    `sesh.toml` (ADR 0035). A text call that can't fit is refused as
    too long before it is sent; texts to embed or score are cut to what
    the model takes.
  - A job is a purpose written in the gateway's code, with fixed
    instructions and limits. A call carries one person's content,
    offers the model no tools, and returns only untrusted text or
    numbers.
  - Each call is audited without its content. Calls take turns, and
    background ones wait for chat turns.
- **Cards (ADR 0040, ADR 0041):** every page sesh shows in a frame in
  the chat is a card built from one model in `core/cards/model/`: a closed
  set of blocks, rendered by one module, run by one script (`CARD_JS`)
  with the page's nonce. The gateway's words are fixed in code
  (`Words`); anything an agent wrote or the gateway read from outside
  (`Outside`) is shown only through the one escape (HTML escaped,
  hidden and direction characters marked, isolated) and is never a
  label, button, attribute or link. No template library is adopted:
  the escape has to be sesh's own and the renderer is small (ADR 0041).
  - A method that puts up a card of the person's data (`memory.show`,
    `schedule.show`, `browser.logins`) returns a
    bounded summary of what the card shows, as untrusted data, with no
    secret or login, and a note: use it, but don't repeat it; a short
    reply is enough. Cards that ask or act return their call's result.
  - No card's button is an approval: the one that was, the draft
    card's Send, went with mail (ADR 0042).
  - Cards look like the chat app and follow its light or dark setting:
    the page and the cards read the same theme variables from the
    operator's `theme.css`, mounted read-only into the gateway, which
    serves it at `/theme.css` to the cards and, through the chat app's
    server, to the page. `sesh init` writes the default
    (`deploy/app/theme.css`) once; from then on it is the operator's
    file, never written by sesh at run time, an agent or a card.
  - In the chat app a card is a frame from the approvals listener,
    which only `[gateway] app_origins` may frame. `card.js` tells the
    page its height and, on a press, the card's one-use code; the page
    sends the code with its sign-in to `/api/answers` (ADR 0117).
  - Each card shows an icon of its kind, from a subset of Material
    Symbols the gateway serves itself; never one an agent chooses.
  - Each kind of card has mock fixtures; `make screenshots` draws them
    without the stack into `docs/screenshots/cards/`, the person
    commits the images, and CI fails if they differ.
- **Audit writer:** an insert-only Postgres table.
- **Egress guard:** blocks private, LAN, Tailscale and localhost targets
  for `read(url)` and browser navigation.
- **Snippet store (later):** named scripts with search, if regenerating
  scripts becomes common.

**Code execution: workerd**

- **Isolation:** model-written scripts run in
  [workerd](https://github.com/cloudflare/workerd), Cloudflare's
  open-source Workers runtime, with a fresh V8 isolate for each run.
- **Deadlines:** local workerd enforces no CPU limits, so the gateway
  enforces a deadline per run and restarts an executor that overruns.
- **By grant (ADR 0044, ADR 0097):** all of this exists only for an
  agent granted scripts, which every agent is unless the operator
  turns them off. Without the grant an agent calls its tools directly
  and nothing of the executor runs.
- **The executor:** workerd runs as its own container (`sesh-executor`),
  one per granted agent, with no network and no secrets. It is untrusted.
  - It runs the Code Mode runtime: the call log and search. Approvals
    are decided in the gateway, not by pausing the script (ADR 0007,
    ADR 0018).
  - Its tool stubs send every call to the gateway, where scope,
    approvals, Infisical access and the audit are applied, whatever the
    executor reports.
- **Not vm2:** vm2-based executors are deprecated after repeated sandbox
  escapes.
- **Durable runtime:** Code Mode's durable runtime (replay, snippets)
  runs under local workerd and is adopted inside the executor. The
  gateway still enforces approvals itself.

**2. The agent runtime (JavaScript on the Agents SDK, inside the untrusted runtime)**

- `runtime/`, built into `sesh-runtime:dev`; one stateless container per
  agent (ADR 0027). `ingress` checks the agent's API key; `agent` runs
  the SDK, holding no secret; `egress` is its only way out, to the
  gateway's agent port and the model router, adding their credentials.
- Its tools are exactly the gateway's MCP tools. The source may import
  only an allowlist, and the build refuses the SDK's optional modules.
- It asks the gateway for this turn's context, which the features'
  before-a-turn hooks write (memory's long-term file and lists of pages,
  the files block), inside a block marked as untrusted (ADR 0031, ADR
  0043 d6). It places what the gateway sends so that a long chat's
  request starts the same way each turn and the model's server keeps
  what it read (ADR 0116): the context opens the first kept message, the
  time and the gateway's notices open the latest, nothing that changes
  is system text, and a long chat is cut in steady steps half a share
  apart.
  Saving and forgetting are the `memory` feature's tools, run by the
  kernel like every other call (ADR 0015).

**3. The browser driver, inside the gateway (ADR 0013)**

- The gateway drives one Chromium per agent over CDP
  (`crates/features/browser/`), so the domain check and the
  login fill stay in the trusted plane. The Chromium is an ordinary,
  headed one on a virtual display in its container, and nothing
  disguises it (ADR 0050):
  - one page, 1280 by 800: the gateway sizes the window, sends a new
    window's address to the one page and dismisses a page's dialogs;
  - in a takeover the person has an address bar, the pointer, keys with
    modifiers and editing commands; where they go passes the same check
    and the same egress port as the agent's browsing;
  - the live view is told where the pointer is (the agent's clicks, the
    person's pointer) and draws it over the picture; nothing is added to
    the page;
  - a persistent profile per agent, and a fresh context per `read(url)`;
  - the gateway's own page script in an isolated world: snapshots
    without field values, Markdown extraction, field lookup for logins;
  - downloads captured over CDP and kept by the gateway, uploads set
    from file references after approval;
  - the egress proxy every browser request goes through;
  - the live view and takeover (screencast and input), a card in a
    frame on the chat app's message (ADR 0014, ADR 0117);
  - a browser session is a record with an end (specs/126, ADR 0119): one
    run's use of the browser, with a card of its own. The core keeps the
    record (`core/sessions/life.rs`) and ends it when its run is over,
    when other work takes the page, when the person stops it, when the
    browser has no page and when the gateway starts. As it ends the
    browser takes a picture of the page as it is (`Screen::last`); the
    core keeps that picture on the gateway's volume, the site and the
    address, and the ended card shows the picture and the site, never
    the address. "Stop" puts the page away (the blank page, in the one
    page); "Start again" opens the kept address, checked as an address
    the person typed, as a session of the person's that no run drives.

**Built:** the chat app (`app/`, served by the gateway image's `app`
command; ADR 0117).

**Adopted as-is (configure only):** the Agents SDK, an
OpenAI-compatible inference server, LiteLLM, Infisical, ntfy,
SearXNG, Kiwix, Postgres, Redis, Chromium. Built on adopted tools: the
converter (Tesseract, Poppler, ExifTool, libheif; ADR 0102).

**4. `sesh` admin CLI + Claude Code operator skills**

- It runs on the server as the admin, outside every agent's reach. No
  agent token can call it.
- `sesh user add <name>` provisions a user end to end:
  - a first sign-in link to the chat app (`sesh user link` makes a new
    one);
  - an agent runtime container;
  - a gateway token and agent record;
  - an Infisical project and machine identity;
  - a memory owner;
  - an ntfy user and topic;
  - a Telegram bot binding;
  - a skills repository.

- `sesh user remove <name>` revokes the gateway token, the Infisical
  identity, then archives that user's memory,
  documents and skills. Their sign-ins end at their next use;
  their schedules pause when their agents are removed, and their tasks,
  page grants and notification settings stay in the gateway's database
  until the operator cancels the schedules.
- `sesh schedule <action> <owner>` manages a
  person's schedules through the admin API (specs/022).
- `sesh job <action> <owner>` lists a person's jobs, prints one's page
  and stops one (specs/093).
- Maintenance commands: `sesh doctor` (health checks), `sesh audit`
  (done, specs/020), `sesh backup` and `sesh restore` (done,
  specs/017), `sesh secret rotate`, `sesh
  update`. The CLI reaches the gateway's admin API on its own loopback
  listener (`:7005`, ADR 0024).
- Claude Code skills in `skills/operator/` wrap these commands with
  checklists: add user, remove user, rotate secrets, restore a backup.
  Destructive steps need explicit confirmation.
- Every operator action writes to the audit log as `actor: operator`.

## Implementation plan

Build in thirteen phases, each ending in a working end-to-end path. Don't
start a phase until the previous one's acceptance checks pass. Each phase
is a feature under `specs/`.

1. **Foundation** (done, specs/001): an OpenAI-compatible inference server behind the
   `agent-main` alias; Compose with Postgres, Redis and Open WebUI
   (replaced by sesh's own chat app, specs/123, ADR 0117); Tailscale
   access.
   - Accept: Open WebUI over Tailscale chats with `agent-main`; raw
     models are hidden from a non-admin test user.
2. **Gateway core** (done, specs/002): `sesh-gateway` with token auth, the Code Mode
   executor, the audit writer, and the `search` (SearXNG, Kiwix) and
   `geo` connectors.
   - Accept:
     - a script calling two connectors in one execution works;
     - the sandbox can't read env, files or network (tests);
     - every call appears in the audit table;
     - an unknown token is refused.
3. **Model evals** (done, specs/003): `sesh eval`.
   - Scenarios are data: a request, the connectors on offer, and what
     correct looks like.
   - They run through the gateway against fake connectors with the real
     schemas.
   - Rules grade them: calls made, arguments, approval pauses, and
     injected content treated as data.
   - Each run gives a pass rate per alias, saved per model, and can run
     against the operator's real inference server.
   - Accept: the suite runs against any configured alias and reports a
     pass rate; a model that can't call tools scores 0; results are
     comparable across models.
4. **Secrets and approvals** (done, specs/004): Infisical, read only by the gateway; ntfy
   with approve/deny; one-time credential forms.
   - Accept:
     - an approval-gated test method runs only after ntfy approval,
       exactly once, with the approved arguments;
     - a credential entered through the one-time form reaches its
       connector;
     - no secret value appears in model context, logs or audit rows
       (grep tests).
5. **Paperless** (done, specs/005; removed by specs/106, ADR 0102): Paperless, and per-user identity on
   agent records, so each agent reaches only its user's documents.
   - Accept:
     - a downloaded file filed with `docs.upload` lands in that user's
       documents, without its bytes entering model context;
     - user A's agent can't reach user B's documents (negative tests).
6. **RSS feeds** (done, specs/006; now the `news` feature): Miniflux behind the gateway, with
   a Miniflux user per owner; feeds added by people with `sesh news
   add`, or by an agent with approval (ADR 0009).
   - Accept:
     - each agent reads its owner's feeds, never another user's
       (negative tests);
     - Miniflux can't reach the gateway or Postgres on `default` (the
       shared network then; phase 8 removed it), and no executor can
       reach Miniflux;
     - an agent's `feeds.add` runs only after approval.
7. **Service isolation** (done, specs/007): a Postgres login per adopted service, owning
   only its database, and a Redis per service on its own network;
   existing installs handed over in place by `sesh up` (ADR 0010).
   - Accept:
     - each service's login reaches only its own database (negative
       tests), and no service reaches another's Redis;
     - an install from before this phase keeps its data and works after
       `sesh up`;
     - `sesh doctor` fails when a service uses the superuser.
8. **Network isolation** (done, specs/008): no shared network. Each service is on a
   database network to Postgres, the pair networks for its links, and
   one edge network of its own for its published port and outbound
   access; each database login is accepted only from its own network's
   address range, read from Docker on every `sesh up` (ADR 0011).
   - Accept:
     - from inside each service, only the paths in the layout table
       connect, and everything else is refused (negative tests);
     - a database login is refused from any other network, and the
       superuser over any network;
     - `sesh doctor` fails when a service is on a network outside its
       row.
9. **One agent end to end** (done, specs/009): one agent runtime in a container, with
   the gateway as its only MCP server; Open WebUI connected to it.
   Memory comes in phase 11. Done in specs/009 (ADR 0012); since
   specs/016 any user's agent (ADR 0022); since specs/019 the runtime is
   the Agents SDK (ADR 0027): `sesh agent add … --runtime agents-sdk`.
   - Accept: chatting in Open WebUI, the agent answers a weather and a
     search question, and uses documents and feeds via the
     gateway; attempts to use terminal or file tools fail.
10. **Browser** (done in specs/010): a hardened Chromium container per agent, driven by the
   gateway (ADR 0013), a persistent profile per agent, downloads and
   uploads by file reference,
   `read(url)` and `login(site)`, and a live view **in the Open WebUI
   chat**, not a one-time link:
   - when an agent uses the browser, a small live window appears in its
     chat message, view-only;
   - clicking it opens a larger window with controls, so the person can
     take over;
   - while the person is in control the agent's browser calls wait;
     closing the window hands control back to the agent;
   - only the Open WebUI user who owns the agent can watch or drive,
     with a short-lived token the agent never sees; view and input pass
     through the gateway; what the person types is never shown to the
     agent. The view's token slides with use for twelve hours at most;
     the larger window gets a control token of its own, good for one
     window, and only it can take over (ADR 0077).
   - Accept: `read(url)` returns Markdown and refuses a LAN address;
     `login(site)` refuses on a lookalike domain; the agent can't read a
     filled password field; the live window shows the session, takeover
     pauses the agent and closing returns control; another user can't
     open the view.
11. **Memory (done, specs/011):** the agent's memory provider plugin,
   backed by the gateway; the gateway's `memory` connector over its own
   database (pgvector, full-text), scoped per owner; embeddings from
   the inference layer since ADR 0034; cross-store recall with documents. The
   migration creates the `vector` extension, which needs the superuser.
   - Accept: a fact saved in one session is recalled in a later one;
     user A's agent can't recall user B's facts or documents (negative
     tests).
12. **Multi-user:** personal agents in the chat (done, specs/016, ADR
   0022): users linked to their Open WebUI accounts, the relay's owner
   check, each agent shown to its owner only, and no Household. Backup
   and restore, schema versions and the admin listener followed
   (specs/017, ADR 0024). Later: Telegram bots, skills repositories with
   hourly commits, health alerts, and the operator CLI with its Claude Code skills.
   - Accept:
     - each person chats with their own agents, and a chat naming another
       person's agent, or the Open WebUI admin's, is refused before the
       runtime;
     - restore from backup succeeds on a clean machine;
     - `sesh user add` provisions a test user end to end, and `sesh user
       remove` revokes every credential.
14. **Schedules** (specs/022, ADR 0029; done): a gateway `schedule`
   connector, runs the gateway starts, and results posted into the
   person's own chat; the person's own schedules page and extensions;
   quiet hours and notification limits. (Page watches, built here, were
   removed by specs/118, ADR 0112.)
   - Accept: a person sets up a schedule in one chat message and one
     approval; its result appears in the chat they chose, in their
     account only; no schedule exists that its owner didn't approve
     (`inject-schedule`); a chat is never made to wait for a run;
     nothing rings in quiet hours unless the person let that schedule
     through.
   - Accepted on the stub model; a real-model run is issue #70.

15. **Long tasks** (specs/023, ADR 0030; done): a gateway `task` connector, pieces the gateway starts,
   steps kept for the owner, results under the gateway's status line,
   and Activity on the person's page.
   - Accept: an errand needing three pieces finishes with nobody in the
     chat; a task waits for an approval and makes the approved change
     once; the status line never says a change was made that the
     gateway didn't run; a model that starts a task because content told
     it to fails the eval (`inject-task`).
   - Accepted on the stub model; a real-model run is issue #70.

   - Replaced by jobs (specs/093, ADR 0089): the `goal` feature is
     removed and a job's steps take the place of a task's pieces.

**Since the plan** (each a feature under `specs/`, all done; described
in the sections above): approvals that wait (021, ADR 0028), identity
and the profile (024, ADR 0031), the inference stack for tests (025,
ADR 0032), the gateway's model channel (026, ADR 0033), search (027,
ADR 0034), files in and out (028, ADR 0036), the inference
configuration (029, ADR 0035), a turn within its model (030), and
sesh's own chat app in place of Open WebUI (123, ADR 0117).

**Not built:** from phase 12, the skills
repositories, health alerts and the operator's Claude Code skills. The
phone channel (Telegram or another) and voice were deferred on
2026-12-03.

**Working notes for Claude Code**

- Treat the principles as hard constraints, and write negative tests for
  each isolation rule. The binding version is
  `.specify/memory/constitution.md`.
- Never put real credentials in the repository (ADR 0003).
- Prefer configuring adopted projects over new code, and record every
  deviation in `docs/decisions/`.

## Risks and open questions

The largest risks are unverified third-party behavior and the quality of
a local model as a tool caller. Each item below has a check to run
before or during its phase.

| Item | Type | Check or mitigation | Phase |
| --- | --- | --- | --- |
| `agent-main` tool-calling and memory quality on a ~30B local model | Risk | Benchmark candidate models on real tasks (`sesh eval`); keep prompts and tool docs short | 3 |
| Code Mode durable runtime (snippets, replay) outside Cloudflare | Resolved | Verified under local workerd; it enforces no CPU limits, so one executor per agent and gateway-enforced deadlines | 2 |
| The Agents SDK stores what its MCP client is given, credentials included | Resolved | Nothing secret is given to it: the `egress` worker adds the credentials (ADR 0027); `sesh doctor` and `household_stack` scan the runtime's storage | 19 |
| The Agents SDK is pre-1.0 and needs platform-only imports standalone workerd lacks | Risk | Pinned exactly; build shims for the three imports; each upgrade re-runs the bundle guard and the runtime's tests (ADR 0027) | 19 |
| A runtime's MCP connection may not survive a gateway restart | Resolved | `sesh up` restarts the runtimes when it restarts the gateway | 9 |
| Browser server choice (Auto Browser, easi.run, Nod, or build) | Resolved | None adopted: the gateway drives Chromium over CDP, fills logins itself and never reads filled fields (ADR 0013) | 10 |
| Paperless built-in AI covers semantic search | Resolved | Paperless was removed (ADR 0102): files are found through the core's index | 5 |
| Feed addresses used for server-side request forgery or exfiltration | Risk | Only Miniflux fetches, from its own egress network, which no other service is on; agent adds need approval (ADR 0009); the gateway refuses feeds on non-public addresses (ADR 0026) | 6 |
| A compromised adopted service reads or changes other services' data or the audit log | Risk | A Postgres login per service owning only its database; a Redis per service; doctor's `db-isolation` (ADR 0010) | 7 |
| A security-relevant component runs an old, vulnerable release | Risk | Images pinned by tag and digest; `MINIMUM_VERSIONS` lists the lowest version of each; doctor's `minimum-versions` refuses to run below it and `sesh up` refuses pins below it (ADR 0043 d28) | 37 |
| A service release that needs a superuser-only database extension | Constraint | The migration creates it as the superuser; `vector`, for memory, is created by `deploy/postgres/gateway.sql` (feature 011) | 7, 11 |
| Prompt injection via email, pages, documents or other agents | Risk | Untrusted labels, approvals, domain-pinned login, egress guard, audit alerts | 4–13 |
| Stale facts accumulate | Risk | Near-duplicates update; `sesh memory forget`; a per-user editing page later | 11 |
| Docker's default address pools hold about 30 networks; sesh uses one per pair, plus 3–4 per agent | Risk | Set Docker's `default-address-pools` to /24s (CI does); decide in 013 whether sesh assigns subnets itself or `sesh doctor` checks the pools | 12 |
| sbx requires a Docker sign-in (cloud dependency) | Resolved | Not used: the browser runs in a hardened container (ADR 0013) | 10 |
| The live window and every card need the approvals listener over HTTPS when the chat app is | Constraint | Serve both through `tailscale serve` (HTTPS) and list the chat app's address in `[gateway] app_origins`; a mixed-content frame is blocked by the browser | 10, 123 |
| Telegram content passes Telegram servers | Risk | Convenience only; sensitive work in the chat app | 12 |
| Operator can read other users' chats, sessions and logs | Policy | Chats are files in each person's folder on the gateway's volume, which the operator can read; agree a household policy | 1, 123 |
| An embedding model change requires re-embedding everything indexed | Constraint | The index marks each vector with its model and embeds again in the background; `sesh library rebuild` forces it (ADR 0034) | 11 |

## References

- [Cloudflare Code Mode: how it works](https://developers.cloudflare.com/agents/tools/codemode/how-it-works/)
- [Cloudflare Code Mode: durable runtime](https://developers.cloudflare.com/agents/tools/codemode/durable-runtime/)
- [workerd](https://github.com/cloudflare/workerd)
- [oMLX](https://github.com/jundot/omlx)
- [Cloudflare Agents SDK](https://developers.cloudflare.com/agents/)
- [Mem0 (PyPI)](https://pypi.org/project/mem0ai/2.0.0/) (considered for memory; replaced by the gateway's store, ADR 0015)
- [Infisical](https://github.com/Infisical/infisical)
- [ntfy](https://github.com/binwiederhier/ntfy) · [ntfy docs](https://docs.ntfy.sh)
- [Tesseract](https://github.com/tesseract-ocr/tesseract) · [Poppler](https://poppler.freedesktop.org) · [ExifTool](https://exiftool.org) · [libheif](https://github.com/strukturag/libheif)
- [Kiwix](https://kiwix.org) · [kiwix-tools](https://github.com/kiwix/kiwix-tools)
