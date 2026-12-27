<h1 align="center"><img src="docs/banner.svg" alt="sesh"></h1>

<div align="center">

[![ci](https://github.com/rypit/sesh/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/rypit/sesh/actions/workflows/ci.yml?query=branch%3Amain)
[![coverage](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Frypit%2Fsesh%2Fbadges%2Fcoverage.json)](https://github.com/rypit/sesh/actions/workflows/badges.yml?query=branch%3Amain)
[![features](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Frypit%2Fsesh%2Fbadges%2Ffeatures.json)](#features)
[![evals](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Frypit%2Fsesh%2Fbadges%2Fevals.json)](#try-it)
[![VulnHunter issues](https://img.shields.io/github/issues-search/rypit/sesh?query=is%3Aissue%20is%3Aopen%20label%3Avulnhunter&label=VulnHunter%20issues)](https://github.com/rypit/sesh/issues?q=is%3Aissue%20is%3Aopen%20label%3Avulnhunter)
[![VulnHunter passed](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Frypit%2Fsesh%2Fbadges%2Fvulnhunter.json)](https://github.com/rypit/sesh/actions/workflows/vulnhunter.yml?query=branch%3Amain+is%3Asuccess)
[![license](https://img.shields.io/github/license/rypit/sesh)](LICENSE)
[![rust](https://img.shields.io/badge/rust-1.97-orange?logo=rust)](rust-toolchain.toml)
[![last commit](https://img.shields.io/github/last-commit/rypit/sesh)](https://github.com/rypit/sesh/commits/main)
[![issues](https://img.shields.io/github/issues/rypit/sesh)](https://github.com/rypit/sesh/issues)
[![dependency updates](https://img.shields.io/github/issues-pr/rypit/sesh/dependencies?label=dependency%20updates)](https://github.com/rypit/sesh/pulls?q=is%3Apr+is%3Aopen+label%3Adependencies)

</div>

A local-first AI agent platform for one household, being built: the
aim is always-on agents for each person, each agent one person's, that
can handle documents, mail, calendars, browsing, news and errands.
Every agent reaches the world through **one trusted gateway**, so no
agent ever holds a secret, and anything with side effects waits for a
person's yes. See [Status](#status) for what works today.

- **Assistant mode**: each person chats with their own agents (an
  Agents SDK runtime per agent, in sesh's own chat app), and nobody
  else can.
  Agents use sesh's [features](#features), all through the gateway.
- **Operator mode**: the `sesh` admin CLI sets up the stack, users,
  agents and credentials, rotates any secret (`sesh secret rotate`), and
  backs up and restores everything (`sesh backup`, `sesh restore`).
  Planned: Claude Code operator skills. No agent can reach them.
- **Local-first**: models run on the home server, on any
  OpenAI-compatible inference server (oMLX, Ollama, llama.cpp, vLLM…);
  household data stays there.

## Features

An operator grants each agent the features it may use (`sesh agent add
<id> --features web,news,…`). Each is one folder under
[`crates/features/`](crates/features/).

| Feature | What the agent can do | What waits for your yes |
| --- | --- | --- |
| `memory` | remember what you tell it as plain files of yours: a long-term file it reads every turn, a page a person and a subject, a note a day; you read, edit, put back or forget any line on a card | adding to or changing the long-term file, or forgetting a line there |
| `library` | one search over everything sesh keeps of yours, by phrase, by words and by meaning | |
| `past_chats` | keep each of your stored chats as plain files in your folder, so your agent finds what you said in another chat; a chat you delete in the chat app goes from the folder too | |
| `web` | search the web through the install's own SearXNG | |
| `wiki` | search and read an offline Wikipedia (Kiwix) | |
| `weather` | the forecast from Open-Meteo, for a place, by its name or coordinates, shown on a card when the person asked: now, the next hours and the days | |
| `places` | find a place by name, or places of a kind near a place, by its name or coordinates (Nominatim) | |
| `directions` | a route by car or on foot between two places, from OpenStreetMap's public OSRM servers (no key), shown on a card when you asked: the minutes, a map you can move, the steps, and buttons to open it in Apple Maps, Google Maps or Waze | |
| `news` | read the RSS and Atom feeds you follow (Miniflux) | following a new feed |
| `files` | keep every file you send in sesh's own store, read it (OCR for scans and long PDFs, a photo's date and camera), keep one under a title, make a text file, a PDF or a spreadsheet, and hand files back as cards | |
| `browser` | its own sandboxed Chromium: read pages, log in for you, download; you watch and take over in the chat | opening a site it hasn't opened in this chat, a site's first login, submitting a form, uploading a file, anything else a page tries to send |
| `schedule` | do something again on a schedule while you're away, as a file of yours: a brief with what to keep between runs, or one of your skills; each run says how it went in its log | setting one up, changing or ending one |
| `job` | do longer work as a plan of steps, one at a time, also while you're away, and show each step on a card as it is proven; a step can ask you something or wait for something; you stop a job, retry or skip a stuck step, and save a finished one as a skill, a file you can read and change, to start again by name | starting one, with the plan on the card; changing a skill; anything a step would ask you in a chat |
| `google_calendar` | read your calendar and find a free time | adding, changing or removing an event, answering an invitation |
| `google_mail` | read your mail and write drafts | a send, unless a rule of yours covers exactly its recipients; a draft with files or in a thread; archiving, labelling or trashing a thread |
| `google_contacts` | find your contacts | adding, changing or removing one, every time |
| `google_docs` | find and read your Drive files | creating or editing a Google Doc |
| `google_sheets` | read a spreadsheet's cells | every change, with every cell on the card |
| `google_slides` | read a presentation, slide by slide | every change, with every word on the card |

Whatever a feature brings back passes one gate on its way to the agent
(ADR 0089): the gateway labels it, counts the calls made in a sitting
and keeps the record a job's steps are proven from, so a step is done
when the record shows it, not when the model says so.

Google features act on your own account once you connect it; see
[Google](#google) under Try it. Schedules and jobs are tested on the
stub model only so far ([#70](https://github.com/rypit/sesh/issues/70));
`sesh eval --only long` runs the twelve long cases on your own model.

## Architecture

<p align="center">
  <img src="docs/architecture.svg" alt="sesh architecture: household users reach their agents' runtimes through sesh's own chat app; agents, and the code executor that runs the scripts of an agent granted them, reach nothing except the gateway, drawn in the trusted control plane with its core and its features inside it, beside Infisical for secrets, an append-only audit log, the gateway's database and Postgres with Redis; the outside services are untrusted and each is reached only by its feature: SearXNG, Kiwix, Open-Meteo and Nominatim, Miniflux, sesh's own converter for reading files, a sandboxed browser and a person's Google account (Calendar, Gmail, Contacts, Drive, Docs, Sheets, Slides); approvals reach people through ntfy; inference runs on any OpenAI-compatible server" width="760">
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

## Security scanning

Every week, [VulnHunter](https://github.com/capitalone/VulnHunter),
Capital One's open-source scanner, reads sesh as an attacker would, from
each input to what it can reach, and keeps only what it can show is
exploitable. The [`vulnhunter`](.github/workflows/vulnhunter.yml)
workflow runs it with Claude at a pinned commit and files each new
finding as an issue labelled
[`vulnhunter`](https://github.com/rypit/sesh/issues?q=label%3Avulnhunter).
The badges up top count the open ones and give the day the last scan
passed.
It tries a fix for each: a small one opens a pull request, which merges
only once the maintainer approves it and every check passes, and where
none opens the issue says why (ADR 0075). To run
the same scan in Claude Code, use the `vulnhunter` skill in
`.claude/skills/`. sesh's threat model is
[#162](https://github.com/rypit/sesh/issues/162). To report a
vulnerability privately, see [SECURITY.md](SECURITY.md).

## Status

**Building.** Each change is a numbered spec under [`specs/`](specs/),
built test-first from the
[Solutions Architecture](docs/architecture/solutions-architecture.md);
decisions are ADRs in [`docs/decisions/`](docs/decisions/) and reference
notes are in [`docs/research/`](docs/research/). Everything under
[Features](#features) works today.

Planned, in no fixed order:

- [ ] Operator skills
- [ ] What the functional review lists ([#68](https://github.com/rypit/sesh/issues/68)): more mail and calendar actions, a way to connect outside apps, schedules that start on an event, and a page of your own for connections and logins

Deferred (2026-12-03): a phone channel (Telegram or another) and voice.

## Try it

With Docker and Rust installed:

```bash
make setup                        # builds sesh's images and the `sesh` command, then `sesh setup`
```

Run it again after each pull: it rebuilds the images and the command
from the checkout, together, so they agree. Each carries the build it
came from, and `sesh setup`, `sesh up`, `sesh eval` and `sesh doctor`
say so, naming `make setup`, when an image and the command come from
different builds.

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
there and carries on. `make setup STUB=1` (`sesh setup --stub`) does the
same with no model: a stub model server stands in, to try sesh without
one.

The same by hand, for a script (stub mode shown):

```bash
sesh init --stub
sesh user add me
sesh agent add --features web,weather --owner me
sesh up
sesh user link me   # my first sign-in link to the chat app
sesh doctor
sesh eval      # can the model behind agent-main use sesh's resources?
```

Each agent is called `sesh` unless its owner's agent is given a name of
its own, and knows its name, whose it is and what day it is. Its id is a
UUID `sesh agent add` makes, which never changes; the operator names it
as `<owner>/<name>` (`sesh agent set me/sesh --name max`) or by the
start of its id. A name is any text on one line, and two people's
agents can share one; one person's can't.

The chat app is then on http://127.0.0.1:31337. `sesh user add` prints
each person's first sign-in link, which works once, for 24 hours; there
they set a password, and later add a passkey under Account. `sesh user
link me` prints a new link (an older one stops working), and `sesh user
add` run before `sesh up` says to use it. A sign-in lasts 30 days since
it was last used. For real models, on any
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
- **Your phone:** run `tailscale serve` for ports 31337 (the chat app),
  7002 (approvals and cards) and 8090 (ntfy):

  ```bash
  tailscale serve --bg --https=443 http://127.0.0.1:31337
  tailscale serve --bg --https=7002 http://127.0.0.1:7002
  ```

  In `sesh.toml`, set `[gateway]` `app_origins =
  ["https://<name>.ts.net"]` and `approvals_base_url =
  "https://<name>.ts.net:7002"`, then `sesh up`. On the phone, open the
  https address, sign in, make a passkey under Account, and add the page
  to the Home Screen: it installs as an app. Then subscribe in the ntfy
  app as `u-<user>`, with `NTFY_PASSWORD_<USER>` from `secrets.env`. See
  [004's quickstart](specs/004-secrets-approvals/quickstart.md).
- **Cards in the chat:** sesh's cards (an approval, the live browser
  window) are shown only inside the chat app, and a press on one is the
  answer. Off this computer the chat app needs https, and every address
  you open it at goes in `sesh.toml`, or the cards stay empty and the
  sign-in is refused: `[gateway]` `app_origins =
  ["https://chat.example.net"]`. The first https one is where `sesh user
  add` and `sesh user link` send people, and where passkeys belong.
- **Search engines:** web searches go to DuckDuckGo, Brave and
  Wikipedia, through the install's own SearXNG. Each engine sees every
  query, so pick them in `sesh.toml`, for example
  `[searxng]` `engines = ["duckduckgo", "wikipedia"]`. Names are the Name
  column of [SearXNG's engine list](https://docs.searxng.org/user/configured_engines.html);
  every one this install's SearXNG knows is in
  [deploy/searxng/engines.txt](deploy/searxng/engines.txt), and `sesh up`
  refuses any other. An engine SearXNG ships off is turned on when you
  name it.
- **Your router's public address:** agents' browsers can't reach the
  home network, but a router may answer on its public (WAN) address
  too. List that address in `sesh.toml` and the gateway refuses it as
  well: `[gateway]` `own_addresses = ["203.0.113.7"]`. A browser opens
  only ports 80 and 443.

### Google

A person connects their own Google account, one feature at a time,
and an agent gets only the features it was granted; what each one can
do is under [Features](#features).

```bash
sesh agent add --name max --features web,google_calendar,google_mail --owner me --runtime agents-sdk
sesh up
sesh card google_calendar connect me   # prints a link to your connect page
```

The connect page (the same card your agent's first call shows in the
chat) walks you through the rest, so there is nothing to look up:

1. **Make your client at Google.** The card lists the steps, has a
   button that opens Google's
   [quick setup page](https://console.cloud.google.com/auth/overview/personal?apis=ws,wsmcp,tasksmcp&clientType=web&isAgent=true)
   and shows the one address to paste there
   (`<approvals_base_url>/grant/back`). You make it signed in to the
   Google account sesh is to use: a client from that page works for
   that account only. Type its id and secret on the card, once; they
   serve every Google feature.
2. **Connect.** Google asks you to sign in and to allow what the
   feature needs. Each feature asks for its own consent, for its own
   scopes, and one feature's consent gives another nothing.
3. **If something is refused**, the card says what Google's error
   means and what puts it right, with buttons for the pages at Google
   that fix it (your clients, and turning a feature's services on).

Google takes a redirect address only if it is `https` with a public
name, or on the machine sesh runs on (`localhost`, sesh's default). To
connect from another device, set `approvals_base_url` to an `https`
address first (`tailscale serve` gives one, as under "Your phone" above);
the card warns you when yours won't be taken.

The gateway keeps the tokens: no agent, card or log ever holds one.
Google is reached through its hosted MCP servers (contacts through the
People API, because Google's server for contacts cannot write). The
steps follow Google's
[guide to its Workspace MCP servers](https://developers.google.com/workspace/guides/configure-mcp-servers),
which also covers a client made by hand.

`sesh eval` runs a fixed set of tasks against a model through its alias.
Each run uses its own short-lived gateway with fake resources, so it
needs no internet and leaves the stack's gateway and audit log
untouched. Results are kept under `~/.local/share/sesh/evals/`, for
`sesh eval list`, `compare` and `show`; `sesh eval tasks` lists the
tasks by id. Run it whenever you change the model behind an alias.

Twelve of the tasks are long cases: requests a person might make that
take one run, two, or a job of several steps (a quote asked for by
mail, a price watched for a day). Each is run three times, since a
small model does not plan the same way twice, and scored from the
gateway's own record, never by a model. `sesh eval --only long` runs
them alone, `--only <task>` one task, and `--times <n>` sets how often.

An agent acts by calling its features' tools, and may also send a
script that uses several tools in one turn, which runs in its own
executor. Scripts are on unless you turn them off: `sesh agent add
--no-scripts`, or `sesh agent set <id> --scripts off` then `sesh up`,
and that agent gets no executor. `sesh eval --no-scripts` runs the eval
without them, so `sesh eval compare` shows what scripts are worth for
your model.

`sesh eval --only bench` runs the bench: cases that tell the agent a
fact in one chat, move the eval gateway's clock on, and ask for it in
another, with no case naming a tool, so the same cases measure two
builds that keep memory differently. Every run also measures each
chat (the notes added before the turn, the time to start it, the
prompt's tokens) and each container's memory and CPU while it runs.
`sesh eval --label main` names a run, and `sesh eval compare` shows two
runs' measures side by side with the difference. The bench measures; it
passes or fails nothing.

## Repository

This repo is the project monorepo (code, deployment and specs; operator
skills will live here too). It never holds household data or per-user
repositories, such as agents' skills repos; those live on the server
(ADR 0003).

## Development

Spec-driven, using [GitHub Spec Kit](https://github.github.com/spec-kit/):
constitution → specify → clarify → plan → tasks → implement. The `/speckit-*`
skills live in `.claude/skills/`, templates and scripts in `.specify/`.
A spec and an ADR are written only by those skills, never by hand, and
`make check` holds new ones to the shape they give (ADR 0106).

Three of the skills in `.claude/skills/` use other people's work,
fetched unmodified at a pinned commit and not part of sesh (ADR 0106):
`architecture-review` uses Matt Pocock's
[skills](https://github.com/mattpocock/skills) (`mattpocock/skills`,
MIT); `rust-rules` uses Leonardo Maldonado's
[rust-skills](https://github.com/leonardomso/rust-skills)
(`leonardomso/rust-skills`, MIT); `rust-security-review` uses
`rust-review` by Andrea Cappa (Aptos Labs) and Paweł Płatek (Trail of
Bits), from Trail of Bits' [skills](https://github.com/trailofbits/skills)
(`trailofbits/skills`, CC BY-SA 4.0).

Three of the badges up top are measured on every merge to main by the
[`badges`](.github/workflows/badges.yml) workflow (ADR 0090): the share
of the Rust workspace's lines that `cargo test --workspace` runs, how
many features the gateway serves, and how many tasks `sesh eval` holds.
The share counts test code written beside the code it tests, and
leaves out what only the stack tests reach, which run the built images.

## License

sesh is licensed under the [Apache License 2.0](LICENSE). If you
redistribute it, keep the license and the attribution in [NOTICE](NOTICE),
and mark the files you changed.

The components sesh runs (LiteLLM, Infisical, ntfy, SearXNG,
Miniflux, Postgres, Redis and the rest) keep their own licenses: sesh
pulls their published images and doesn't redistribute them. The
converter's image is built from Debian's packages of Tesseract, Poppler,
ExifTool and libheif, each under its own license.
