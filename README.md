# sesh

<p align="center">
  <img src="docs/banner.svg" alt="sesh: the name settles out of noise inside a circuit, and pulses run from one side, through the name, to the other, as an agent's calls go through the gateway" width="700">
</p>

[![ci](https://github.com/rypit/sesh/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/rypit/sesh/actions/workflows/ci.yml?query=branch%3Amain)

A local-first AI agent platform for one household, being built: the
aim is always-on agents for each person, each agent one person's, that
can handle documents, mail, calendars, browsing, news and errands.
Every agent reaches the world through **one trusted gateway**, so no
agent ever holds a secret, and anything with side effects waits for a
person's yes. See [Status](#status) for what works today.

- **Assistant mode**: each person chats with their own agents (an
  Agents SDK runtime per agent, in Open WebUI), and nobody else can. Agents use web search
  (SearXNG), Wikipedia (Kiwix), weather, places, their owner's documents (Paperless-ngx), news
  (Miniflux), files, a sandboxed browser, schedules, goals and memory, and, once their owner
  connects a Google account, its calendar, mail, contacts, Drive files, documents, spreadsheets
  and presentations, all through the gateway.
- **Operator mode**: the `sesh` admin CLI sets up the stack, users,
  agents and credentials, rotates any secret (`sesh secret rotate`), and
  backs up and restores everything (`sesh backup`, `sesh restore`).
  Planned: Claude Code operator skills. No agent can reach them.
- **Local-first**: models run on the home server, on any
  OpenAI-compatible inference server (oMLX, Ollama, llama.cpp, vLLM…);
  household data stays there.

## Architecture

<p align="center">
  <img src="docs/architecture.svg" alt="sesh architecture: household users reach their agents' runtimes through Open WebUI; agents, and the code executor that runs the scripts of an agent granted them, reach nothing except the gateway, drawn in the trusted control plane with its core and its features inside it, beside Infisical for secrets, an append-only audit log, the gateway's database and Postgres with Redis; the outside services are untrusted and each is reached only by its feature: SearXNG, Kiwix, Open-Meteo and Nominatim, Miniflux, Paperless-ngx, a sandboxed browser and a person's Google account (Calendar, Gmail, Contacts, Drive, Docs, Sheets, Slides); approvals reach people through ntfy; inference runs on any OpenAI-compatible server" width="760">
</p>

The diagram shows the whole design; [Status](#status) says which parts
are built. Agents are untrusted; the gateway is their only way out.
Approvals and one-time links go from the gateway to people through ntfy,
never through an agent. The design is in the
[Solutions Architecture](docs/architecture/solutions-architecture.md);
see [`docs/architecture/`](docs/architecture/) to update the diagram.

## Guarantees

The [constitution](.specify/memory/constitution.md) is binding. In short:

- Agents are untrusted; the control plane (gateway, secret store,
  approvals, audit log) is the only trusted zone.
- One way out: agents have no tools except the gateway.
- Agents never see secrets; logins are filled by the gateway.
- Each user's agent reaches only that user's data.
- Side effects need a human yes, written by the gateway, not the agent.
- Every guarantee has an automated check.

## Status

**Building.** The build follows the
[Solutions Architecture](docs/architecture/solutions-architecture.md)'s
phases, and what has followed them, each a feature under `specs/`. Decisions are
in [`docs/decisions/`](docs/decisions/) and reference notes in
[`docs/research/`](docs/research/).

- [x] 001 Foundation ([`specs/001-foundation/`](specs/001-foundation/)): chat in Open WebUI with a local model behind an alias
- [x] 002 Gateway core ([`specs/002-gateway-core/`](specs/002-gateway-core/)): the gateway, sandboxed scripts, search and weather, audit
- [x] 003 Model evals ([`specs/003-model-evals/`](specs/003-model-evals/)): a pass rate for any model as a tool caller
- [x] 004 Secrets and approvals ([`specs/004-secrets-approvals/`](specs/004-secrets-approvals/)): a secret store only the gateway reads; approvals on your phone
- [x] 005 Paperless, with per-user identity ([`specs/005-google-paperless/`](specs/005-google-paperless/)): your documents, never anyone else's
- [x] 006 RSS feeds (Miniflux) ([`specs/006-rss-feeds/`](specs/006-rss-feeds/)): feeds per person, added with approval
- [x] 007 Service isolation ([`specs/007-service-isolation/`](specs/007-service-isolation/)): a database login and a Redis per service
- [x] 008 Network isolation ([`specs/008-network-isolation/`](specs/008-network-isolation/)): no shared network; each service reaches only its neighbours
- [x] 009 One agent end to end ([`specs/009-one-agent/`](specs/009-one-agent/)): an agent in Open WebUI, using everything through the gateway
- [x] 010 Browser ([`specs/010-browser/`](specs/010-browser/)): reading pages, logging in for you, downloads and uploads, with a live view and takeover inside the chat
- [x] 011 Memory ([`specs/011-memory/`](specs/011-memory/)): facts recalled across chats, per person, never anyone else's
- [x] 012 Approvals redesign ([`specs/012-approvals-redesign/`](specs/012-approvals-redesign/)): you see the whole action, in full, and approving carries it out
- [x] 013 Review fixes ([`specs/013-review-fixes/`](specs/013-review-fixes/)): nothing changes without an audit record, an adversarial eval for every connector, and the production settings tested too
- [x] 014 Secret rotation ([`specs/014-secret-rotation/`](specs/014-secret-rotation/)): rotate any secret end to end, a secret-store setup that survives a failure, and no key silently regenerated
- [x] 016 Personal agents only ([`specs/016-personal-agents/`](specs/016-personal-agents/)): each person chats with their own agents and nobody else can; no shared Household
- [x] 015 Policy core ([`specs/015-policy-core/`](specs/015-policy-core/)): standing rules ("always allow", "always deny"), and an approval card in the chat
- [x] 017 Operations ([`specs/017-operations/`](specs/017-operations/)): one-archive backup and restore, schema versions checked on upgrade, the admin API off the phone's port, and a doctor check of the phone path
- [x] 018 Open WebUI hardening ([`specs/018-webui-hardening/`](specs/018-webui-hardening/)): the chat carries only plain replies, Open WebUI's own ways out are off, and replies can't load outside content
- [x] 019 Agents SDK runtime ([`specs/019-agents-sdk-runtime/`](specs/019-agents-sdk-runtime/)): each agent runs on the Agents SDK, holding no credential, with only the gateway and the model router to reach
- [x] 020 Hardening ([`specs/020-hardening/`](specs/020-hardening/)): size limits on every outside reply, feeds kept off the home network by the gateway, `sesh audit` with retention and refusal alerts, login flood limits, and checks for two principles
- [x] 021 Approvals that wait ([`specs/021-approvals-that-wait/`](specs/021-approvals-that-wait/)): your agent waits a moment for your yes or no instead of asking you to repeat yourself, and hears what you decided later without making the call again
- [x] 022 Schedules ([`specs/022-schedules/`](specs/022-schedules/)): ask once, and your agent does it again on a schedule, or when a page changes, while you are away, posting the result into your chat; your own page to pause, extend or cancel, and your own quiet hours. Tested on the stub model only; a real-model run is issue #70.
- [x] 023 Long tasks ([`specs/023-long-tasks/`](specs/023-long-tasks/)): hand your agent an errand that takes longer than one reply; it carries on while you are away, waits for your approval or for a login you haven't stored yet, and posts the result under a status line sesh writes itself. Your page shows what your agents did. Tested on the stub model only (#70).
- [x] 024 Identity and profile ([`specs/024-identity-and-memory/`](specs/024-identity-and-memory/)): each agent knows its name, who it helps and what day it is; it saves what you tell it about yourself, keeps a small profile of you on every turn, and you have a page to see and forget what it remembers
- [x] 025 Inference stack for tests ([`specs/025-inference-stack/`](specs/025-inference-stack/)): a tiny chat, embedding and reranking model the tests can run against, never part of an install
- [x] 026 Model channel ([`specs/026-model-channel/`](specs/026-model-channel/)): the gateway's own restricted way to a model for single-purpose jobs such as reading a file, with fixed instructions, no tools, and a key that reaches nothing else
- [x] 027 Search ([`specs/027-search/`](specs/027-search/)): one search across everything of yours that sesh keeps, by exact phrase, by words and by meaning, best first. The embedding and reranking models run on your inference server; sesh no longer runs one of its own. Quality on real models is measured with `sesh library check`.
- [x] 028 Files ([`specs/028-files/`](specs/028-files/)): attach a document or a photo to a chat and your agent can read it, find passages in it and answer from it; your files stay in Open WebUI, where you already see and delete them. Your agent can hand files back as cards under its reply: a text, Markdown or CSV file it writes, a PDF or a spreadsheet the gateway makes from its content, or a file it holds (a mail attachment, a stored document, a download). `sesh files list|remove <owner>` is the operator's side, and `[gateway.files] max_age_days` removes files past an age.
- [x] 029 Inference setup ([`specs/029-inference-setup/`](specs/029-inference-setup/)): setup asks for every model sesh needs and how much each takes, an incomplete install doesn't start, and the gateway keeps its own model calls within each model's limit
- [x] 030 Turn budget ([`specs/030-turn-budget/`](specs/030-turn-budget/)): each agent keeps a turn within its model's context limit: the newest part of a long chat, tool results cut to fit and saying so, and a plain reply when a message is too long
- [x] 031 Memory cards ([`specs/031-memory-cards/`](specs/031-memory-cards/)): ask your agent what it remembers and a card appears in the chat where you correct or forget each fact; each one says who changed it last, the agent or you, with its history. Only sesh's own frames appear in a chat, and a previewed page can send nothing out
- [x] 032 Approval summaries ([`specs/032-approval-summaries/`](specs/032-approval-summaries/)): an approval reads as a question and a short summary in sesh's own words, with the whole call one tap away
- [x] 034 Cards in place of links ([`specs/034-cards-in-place-of-links/`](specs/034-cards-in-place-of-links/)): every frame sesh adds to a chat is a card with one look; under a scheduled result or a task's result you pause, extend or cancel it right there, and you can ask your agent to show your schedules and tasks
- [x] 036 Mail, calendar and contacts removed for now ([`specs/036-remove-google/`](specs/036-remove-google/)): taken out before the gateway was reorganised, to return later
- [x] 037 Features and a core ([`specs/037-features-and-core/`](specs/037-features-and-core/), [ADR 0043](docs/decisions/0043-features-and-a-core.md)): the gateway is a core that runs every action the same way, from an agent, a card or the operator, and features, each one folder: `memory`, `library`, `web`, `wiki`, `weather`, `places`, `news`, `docs`, `files`, `browser`, `schedule` and `goal`. `sesh <feature> <action> <owner>` runs any feature's command
- [x] 038 Direct tools, scripts by grant ([`specs/038-direct-tools/`](specs/038-direct-tools/), [ADR 0044](docs/decisions/0044-direct-tools-scripts-by-grant.md)): an agent calls each action as a tool of its own; running scripts is a grant, off unless the operator turns it on
- [x] 039 A person's grant, and their calendar ([`specs/039-google-calendar/`](specs/039-google-calendar/), [ADR 0045](docs/decisions/0045-google-returns-through-its-mcp-servers.md)): you connect your own Google account on a card, and your agent reads your calendar and changes it on your yes. Google is reached only through its hosted MCP servers, and no agent ever holds a token
- [x] 040 Drive files and documents ([`specs/040-google-docs/`](specs/040-google-docs/)): your agent finds and reads your Drive files, and creates and edits a Google Doc on your yes
- [x] 041 Gmail ([`specs/041-google-mail/`](specs/041-google-mail/)): your agent reads your mail and sends as you; a send is asked every time, or covered by a rule of yours for exactly its recipients
- [x] 042 One client a person ([`specs/042-one-client-a-person/`](specs/042-one-client-a-person/)): you type your Google client once; each feature still asks for its own consent
- [x] 043 Contacts ([`specs/043-google-contacts/`](specs/043-google-contacts/), [ADR 0046](docs/decisions/0046-contacts-return-through-the-people-api.md)): your agent finds your contacts, and adds, changes or removes one only on your yes
- [x] 044 MCP request headers ([`specs/044-mcp-request-headers/`](specs/044-mcp-request-headers/)): every request to a hosted MCP server names its method and tool as the protocol now requires
- [x] 045 Sheets ([`specs/045-google-sheets/`](specs/045-google-sheets/), [ADR 0047](docs/decisions/0047-sheets-and-slides-through-their-mcp-servers.md)): your agent reads a range exactly and writes cells, adds rows, empties a range and adds a tab, each on your yes with every cell on the card
- [x] 046 Slides ([`specs/046-google-slides/`](specs/046-google-slides/)): your agent reads a presentation slide by slide and adds a slide, changes or replaces text, and moves or removes a slide, each on your yes
- [x] 048 A guided setup ([`specs/048-guided-setup/`](specs/048-guided-setup/), [ADR 0049](docs/decisions/0049-setup-asks-the-inference-server.md)): `sesh setup` asks for the models, the first person and their agent, then starts everything; it lists your server's models and measures what it can

Planned, in no fixed order:

- [ ] Operator skills
- [ ] What the functional review lists ([#68](https://github.com/rypit/sesh/issues/68)): more mail and calendar actions, a way to connect outside apps, schedules that start on an event, and a page of your own for connections and logins

Deferred (2026-12-03): a phone channel (Telegram or another) and voice.

## Try it

With Docker and Rust installed:

```bash
make images                       # sesh's own images
cargo install --path crates/sesh-cli
sesh setup                        # asks, then starts everything
```

`sesh setup` checks Docker first, opens with a short animated banner
(a still one under `NO_COLOR`, none in a pipe), then asks a few
questions: where
your inference server is (any OpenAI-compatible one), which of its
models are the chat, the embedding and the reranking model, who the
first person is, and what their agent may use. It lists the server's
models for you to pick from, measures the embedding model's vector
size, and offers each model's context limit where the server reports
one. It shows the whole plan, and on your yes writes it, starts the
stack, runs `sesh doctor` and says where to sign in. Nothing is
written before the yes; run it again at any time and it keeps what is
there and carries on. `sesh setup --stub` does the same with no
model: a stub model server stands in, to try sesh without one (it
needs `make images IMAGES="stub gateway executor"`).

The same by hand, for a script (stub mode shown):

```bash
sesh init --stub
sesh user add me
sesh agent add test --features web,weather --owner me
sesh up
sesh doctor
sesh eval      # can the model behind agent-main use sesh's resources?
```

Each agent is shown as `sesh` to its owner and knows its name, whose it
is and what day it is. `sesh agent set test --display-name max` gives
one a name of its own, and `sesh user set me --home Tromsø` says where a
person lives; an agent's id never changes.

Open WebUI is then on http://127.0.0.1:3000 (admin password in
`~/.local/share/sesh/secrets.env`). For real models, on any
OpenAI-compatible server, `sesh init` takes the whole inference
configuration at once, as flags (`sesh setup` asks for the same): a chat model, an embedding model with its vector
size, a reranking model, and how many tokens each takes.

```bash
sesh init --inference-url http://<server>/v1 \
  --model <chat model> --context <tokens> \
  --embed-model <embedding model> --embed-dimensions <size> --embed-context <tokens> \
  --rerank-model <reranking model> --rerank-context <tokens>
sesh up
```

With any of them missing, `sesh init` writes nothing and says which, and
`sesh up` refuses to start. The gateway's MCP endpoint is
http://127.0.0.1:7000/mcp; the test agent's token is in
`~/.local/share/sesh/agents/test.token` (never printed). See the
quickstarts for [001](specs/001-foundation/quickstart.md),
[002](specs/002-gateway-core/quickstart.md) and
[003](specs/003-model-evals/quickstart.md).

**Approvals and credentials:**
- **Approvals:** a side effect waits for a yes. The gateway sends an ntfy
  notification to the agent's owner's private topic (`sesh user list`
  shows it).
  Tapping it opens a page that shows exactly what will run. Approve, and
  the agent's identical call runs once.
- **Credentials:** a person types a site's login on a card in the chat
  when their agent needs it; it goes straight to the secret store,
  Infisical, and only the gateway can read it. The install's own keys
  are made by `sesh init` and `sesh up`.
- **Your phone:** run `tailscale serve` for ports 7002 (approvals) and
  8090 (ntfy), and set `approvals_base_url` in `sesh.toml`. Then
  subscribe in the ntfy app as `u-<user>`, with `NTFY_PASSWORD_<USER>`
  from `secrets.env`. See
  [004's quickstart](specs/004-secrets-approvals/quickstart.md).
- **Cards in the chat:** sesh's cards (an approval, the live browser
  window) are shown only inside your Open WebUI. `sesh up` expects it on
  the same host as `approvals_base_url`. If you open Open WebUI at
  another address, list it in `sesh.toml`, or the cards stay empty:
  `[gateway]` `webui_origins = ["https://chat.example.net"]`.

**Google:** a person connects their own Google account, one feature at
a time, and an agent gets only the features it was granted.

| Feature | What the agent can do | What waits for your yes |
| --- | --- | --- |
| `google_calendar` | read your calendar | adding, changing or removing an event |
| `google_mail` | read your mail and write drafts | a send, unless a rule of yours covers exactly its recipients; archiving, labelling or trashing a thread |
| `google_contacts` | find your contacts | adding, changing or removing one, every time |
| `google_docs` | find and read your Drive files | creating or editing a Google Doc |
| `google_sheets` | read a spreadsheet's cells | every change, with every cell on the card |
| `google_slides` | read a presentation, slide by slide | every change, with every word on the card |

```bash
sesh agent add max --features web,google_calendar,google_mail --owner me --runtime agents-sdk
sesh up
sesh card google_calendar connect me   # prints a link to your connect page
```

Make an OAuth client of your own in the Google Cloud console, with the
redirect address `<approvals_base_url>/grant/back` and the API of each
feature enabled. You type its id and secret once, on the first connect
card; each feature then asks for its own consent, for its own scopes,
and one feature's consent gives another nothing. The gateway keeps the
tokens: no agent, card or log ever holds one. Google is reached through
its hosted MCP servers (contacts through the People API, because
Google's server for contacts cannot write).

`sesh eval` runs a fixed set of tasks against a model through its alias.
Each run uses its own short-lived gateway with fake resources, so it
needs no internet and leaves the stack's gateway and audit log
untouched. Results are kept under `~/.local/share/sesh/evals/`, for
`sesh eval list`, `compare` and `show`. Run it whenever you change the
model behind an alias.

An agent acts by calling its features' tools. To let one also send a
script that uses several tools in one turn, grant it scripts (`sesh
agent set <id> --scripts on`, then `sesh up`): only then does it get an
executor. `sesh eval --scripts` runs the eval that way, so `sesh eval
compare` shows what scripts are worth for your model.

## Repository

This repo is the project monorepo (code, deployment and specs; operator
skills will live here too). It never holds household data or per-user
repositories, such as agents' skills repos; those live on the server
(ADR 0003).

## Development

Spec-driven, using [GitHub Spec Kit](https://github.github.com/spec-kit/):
constitution → specify → clarify → plan → tasks → implement. The `/speckit-*`
skills live in `.claude/skills/`, templates and scripts in `.specify/`.

## License

sesh is licensed under the [Apache License 2.0](LICENSE). If you
redistribute it, keep the license and the attribution in [NOTICE](NOTICE),
and mark the files you changed.

The components sesh runs (Open WebUI, LiteLLM, Infisical, ntfy, SearXNG,
Paperless-ngx, Miniflux, Postgres, Redis and the rest) keep their own
licenses: sesh pulls their published images and doesn't redistribute them.
