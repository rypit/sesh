# Feature Specification: A stack that follows what its agents use

**Feature Branch**: `claude/project-thread-tpa8mp`

**Created**: 2026-12-22

**Status**: Draft

**Input**: The owner, 2026-12-21, "Phase 4 can start after 246 merges"
and "Please remember to use speckit!". Phase 4 of the fixes from the
architectural reviews of main at b382f46 (Claude's and Astra's, in the
owner's channel) was described as: make the stack lighter, with install
profiles and Paperless and Miniflux optional; if the owner leaves Open
WebUI, sesh's own sign-in comes first. PR 246 (specs/106) has since
removed Paperless. Astra's review: "I would offer three installation
profiles. Essential: chat, gateway, approvals, memory, weather,
directions. Personal: Essential plus email, calendar, browser and jobs.
Complete: Personal plus documents, semantic search, news, scripts and
advanced automation. Make optional dependencies follow enabled
capabilities wherever they can be safely omitted." Claude's review: the
stack is heavy for one Mac (about 26 containers for two people), and
"Compose sets no log limit".

## Why

Every install runs every service, whether any agent uses it or not.
SearXNG and its proxy run for an install where no agent may search the
web; Miniflux and its proxy for one where no agent reads news; the file
converter (1 GB memory limit) for one where no agent keeps files. A
person setting up sesh is asked for features one by one, with no
smaller place to start. And no container's log has a size limit, so a
chatty service can fill the Mac's disk.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A service runs only when an agent uses it (Priority: P1)

RJ's install has two agents. Neither is granted web search or news.
`sesh up` starts neither SearXNG nor Miniflux, nor their proxies. When
RJ later adds an agent granted news, the next `sesh up` starts Miniflux
and its proxy. When he removes that agent, the next `sesh up` stops and
removes them.

**Why this priority**: it is the lightening the reviews asked for, and
the profiles in story 2 mean little without it.

**Independent Test**: plan `sesh up` for an install whose agents have
no feature that reaches SearXNG, Miniflux or the converter; none of the
three nor their proxies is started, and each is removed if it runs.

**Acceptance Scenarios**:

1. **Given** no agent granted a feature that reaches SearXNG, **When**
   `sesh up` runs, **Then** neither `searxng` nor `searxng-out` is
   started, and the gateway starts without them.
2. **Given** one agent granted news, **When** `sesh up` runs, **Then**
   `miniflux` and `feeds-out` are started and waited for, as today.
3. **Given** Miniflux runs and the last agent granted news is removed,
   **When** `sesh up` runs, **Then** `miniflux` and `feeds-out` are
   stopped and removed; Miniflux's database and its secrets are kept.
4. **Given** no agent granted a feature that reaches the person's
   files, **When** `sesh up` runs, **Then** the converter is not
   started.
5. **Given** any install, **When** `sesh doctor` runs, **Then**
   `services-healthy` expects exactly the services this install uses,
   and reports none it left out as "not running".

---

### User Story 2 - A person starts from a profile (Priority: P1)

Ana sets up sesh for her household. `sesh setup` asks which profile
each agent starts from: Essential, Personal or Complete, and says what
each brings. She picks Personal for her agent. Its features are those
the gateway lists for Personal, and the stack runs what they use and no
more. The operator can do the same from the command line with
`sesh agent add <id> --profile personal --owner <user>`.

**Why this priority**: a smaller place to start is what makes story 1
reach people who don't know the features by name.

**Independent Test**: from the gateway's list of features and their
profiles, `essential` gives a strict subset of `personal`, which gives
a strict subset of `complete`, which is every feature the gateway
serves; `sesh agent add --profile` grants exactly that subset.

**Acceptance Scenarios**:

1. **Given** the gateway's features, **When** the CLI asks which a
   profile grants, **Then** it reads the answer from the gateway's own
   list, never from a table of its own.
2. **Given** `sesh agent add a --profile essential --owner ana`,
   **Then** agent `a` is granted every feature the gateway lists for
   Essential and no other.
3. **Given** `--profile personal --features news`, **Then** the agent
   is granted Personal's features and news.
4. **Given** a profile name sesh doesn't know, **Then** the command
   fails, names the three, and writes nothing.
5. **Given** `sesh setup`, **When** it reaches an agent's features,
   **Then** it offers the three profiles with what each adds, and still
   takes a list of features or `all` as today.
6. **Given** a feature that needs a person's own account connected
   (a grant), **When** a profile includes it, **Then** it is granted as
   today; connecting the account is still the person's.

---

### User Story 3 - No container's log can fill the disk (Priority: P2)

Every container sesh starts, from Compose's own files or the overlay
sesh writes, keeps at most 30 MB of log (three files of 10 MB), the
oldest dropped first.

**Why this priority**: cheap, and a full disk stops the whole stack.

**Independent Test**: every service in `compose.yaml`, the stub and
inference overlays and the generated overlay carries the same log
limit.

**Acceptance Scenarios**:

1. **Given** the shipped Compose files and any generated overlay,
   **Then** every service has `logging` with driver `json-file`,
   `max-size: 10m` and `max-file: "3"`.

---

### User Story 4 - Rotating a secret of a service that isn't running (Priority: P3)

RJ's install has no agent granted news. He runs
`sesh secret rotate MINIFLUX_DB_PASSWORD`. Today that is refused until
Miniflux runs, which it now never will. A secret applied by settings
alone is rotated: its new value is written and Postgres's login is
changed by the next `sesh up`, and Miniflux reads it when it next
starts. A secret applied through the service itself
(`MINIFLUX_ADMIN_PASSWORD`) is refused, saying that no agent uses
Miniflux, so the account can't be changed until one does.

**Independent Test**: rotate a settings-applied secret whose only
readers are left out of the install; it succeeds. Rotate one applied
through its service; it is refused with that reason.

**Acceptance Scenarios**:

1. **Given** no agent uses SearXNG, **When** `SEARXNG_SECRET` is
   rotated, **Then** it succeeds and names SearXNG as not running.
2. **Given** no agent uses Miniflux, **When** `MINIFLUX_ADMIN_PASSWORD`
   is rotated, **Then** it is refused, and the reason says no agent
   uses Miniflux.

### Edge Cases

- An agent added between two `sesh up`s with a feature that needs a
  service: the service starts on the next `sesh up`, as an agent's
  browser does today. Until then a call to it is refused as an outside
  service that can't be reached ("could not be reached"), as it is
  today when a service is down.
- Miniflux's database: kept whether Miniflux runs or not, so its feeds
  return when news is granted again, and backup and restore need no
  change.
- A secret of a left-out service is still made by `sesh init`, so
  granting the feature later needs no new step.
- The test-only features (`testgate`, `testcred`) belong to no profile.
- The stub and CI stacks: the stack groups that grant every feature
  keep every service; the inference group, whose agents grant memory,
  library and files but neither web nor news, checks that SearXNG,
  Miniflux and their proxies don't run and the converter does.
- Kiwix already starts only when ZIM files exist; an agent's browser
  only for an agent granted browser; an executor only for an agent
  granted scripts. They stay as they are.
- Scripts are a grant of their own, on by default (ADR 0097): a
  profile doesn't change them.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Each feature MUST declare the profile it first belongs
  to: Essential, Personal or Complete. A profile grants its own
  features and those of every smaller profile.
- **FR-002**: The gateway's feature list (`sesh-gateway features`) MUST
  say, for each feature, its profile and the stack services it needs
  started. The CLI MUST learn both from there and name no feature.
- **FR-003**: A feature needs a stack service when it reaches that
  service at a fixed address (its declared outside service) or, for the
  converter, when it reaches the person's own files (`shelf`).
- **FR-004**: `sesh up` MUST start each optional service (SearXNG and
  its proxy, Miniflux and its proxy, the converter) only when at least
  one agent is granted a feature that needs it, and MUST stop and
  remove one that no agent needs.
- **FR-005**: The gateway MUST start without the optional services:
  nothing in Compose makes it wait for one.
- **FR-006**: `sesh doctor`'s `services-healthy` MUST expect the same
  set of services `sesh up` starts.
- **FR-007**: `sesh agent add` MUST take `--profile
  essential|personal|complete`, alone or with `--features`, granting
  the union; an unknown profile fails and writes nothing.
- **FR-008**: `sesh setup` MUST offer the three profiles for an agent's
  features, saying what each adds, and keep taking a list or `all`;
  the answer it offers on Enter stays every feature that needs no
  account connected first (specs/048 FR-008).
- **FR-009**: Every service in every Compose file sesh ships or writes
  MUST cap its log at three files of 10 MB.
- **FR-010**: Rotating a secret whose readers no agent's features need
  MUST succeed when it is applied by settings alone, and MUST be
  refused with that reason when it is applied through the service.
- **FR-011**: Miniflux's database, role and secrets MUST be made and
  kept whether Miniflux runs or not.
- **FR-012**: An ADR MUST record that the stack's optional services
  follow the agents' features (a change to what runs), and the
  architecture document and its diagram MUST say so.

### Key Entities

- **Profile**: Essential, Personal or Complete; ordered; each a set of
  features, the larger including the smaller.
- **Optional service**: a stack service that runs only when a granted
  feature needs it: `searxng` (with `searxng-out`), `miniflux` (with
  `feeds-out`), `converter`.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An install whose agents are all Essential runs five
  containers fewer than today (searxng, searxng-out, miniflux,
  feeds-out, converter), about 1.9 GB less in memory limits; one whose
  agents are all Personal runs two fewer (miniflux, feeds-out).
- **SC-002**: `sesh doctor` passes on such an install with no check
  reporting a left-out service.
- **SC-003**: No container's log grows past 30 MB.
- **SC-004**: The CLI's code names no feature (the principles test
  `the_cli_learns_the_features_from_the_gateway` still passes).

## Assumptions

- Profiles are per agent, because features are granted per agent; an
  install has no profile of its own.
- Changing an existing agent's profile is done as changing its
  features is today (remove and add again); `agent set --profile` is
  not part of this change.
- ntfy stays in every install: approvals, posted results and the
  operator's alerts use it, not one feature.
- Open WebUI stays. sesh's own sign-in, the other half of phase 4 as
  first described, waits for the owner's decision on leaving Open
  WebUI and is not part of this change.

## Clarifications

### Session 2026-12-22

Asked and answered in the owner's absence, from the reviews' text and
the repo's rules; the owner can overturn any in review.

- Q: Do profiles belong to the install or to each agent? → A: Each
  agent. Features are granted per agent and one person's agent may do
  more than another's; the stack runs the union of what they use.
- Q: Which profile is each feature in? → A: Essential needs no service
  beyond the core: memory, library, weather, places, directions,
  schedule. Personal adds what a person's own day needs: job, browser,
  web, files, google_mail, google_calendar, google_contacts. Complete
  adds the rest: news, wiki, google_docs, google_sheets, google_slides.
  Astra's table put web search nowhere, jobs in Personal and documents
  in Complete. Web goes with the browser, since an agent that can
  browse needs a way to find pages. Files goes in Personal, since
  without it an agent can't read what its person uploads in the chat
  (specs/106 made files the one path for every upload); it costs the
  converter's 1 GB limit.
- Q: How does `sesh up` leave a service out: Compose profiles, the
  generated overlay, or the list of services it names? → A: The list it
  names, with a remove for one no longer needed. Compose profiles would
  have to be passed on every one of `sesh`'s Compose calls (backup,
  rotation, the secret store's port) or `--remove-orphans` may remove
  the services; moving the services into the generated overlay would
  move about 150 lines of YAML into Rust strings. The list is already
  how browsers and executors are chosen.
- Q: Is Miniflux's database left out too? → A: No. It is cheap, keeps a
  person's feeds across a pause, and leaves backup, restore, the
  doctor's database checks and the login rules unchanged.
- Q: How large a log? → A: Three files of 10 MB per container, Docker's
  `json-file` driver, so `docker compose logs` keeps working.
- Q: Do profiles change scripts? → A: No; scripts stay a grant of their
  own, on unless the operator turns them off (ADR 0097).
