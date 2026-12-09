# sesh: guarantees stated in the governing documents

Sources read in full: `.specify/memory/constitution.md` (2.2.0, with its amendment notes), `AGENTS.md`, `docs/decisions/0001` to `0043`.
Current rule only: ADR 0012 is superseded by 0027; amended decisions are recorded as they now stand; everything that existed only for Google, mail, calendar or contacts is left out (ADR 0042). ADR 0043 rows are guarantees the reorganised gateway is to keep or newly make.
In Source, `d3` means decision 3 of that ADR. A check in parentheses with "no test name" is one the document describes without naming.

| ID | Guarantee | Area | Source | Checks the source names |
|---|---|---|---|---|
| P-001 | Each agent belongs to exactly one user; there is no shared agent, account or data pool, and no Household owner. | isolation | constitution IV; ADR 0022 d3 | agent_stack, isolation_stack, memory_stack |
| P-002 | An agent's call can reach only its owner's accounts, memory, documents, feeds, files and skills. | isolation | constitution IV | isolation_stack, memory_stack |
| P-003 | The gateway derives every per-user scope from the calling agent's token (agent to owner) at call time; no method takes a user, account or scope argument, and the model never passes one. | isolation | constitution IV; ADR 0008 d1; AGENTS.md |  |
| P-004 | The chat's user is taken only from Open WebUI's signed user header (HS256, a secret shared with the gateway), never from the model or the request. | isolation | constitution IV; ADR 0014 d2 |  |
| P-005 | The chat relay forwards a chat only when the signed user header maps to the agent's owner; anything else gets 403 and nothing reaches the runtime. | isolation | ADR 0022 d1; constitution IV | agent_stack (a chat with another person's agent is refused before it reaches the runtime) |
| P-006 | A refused chat writes exactly one audit row, with no content. | audit | ADR 0022 d1 |  |
| P-007 | The Open WebUI admin is no one's owner: the admin account cannot chat with a person's agent. | isolation | ADR 0022 d1 |  |
| P-008 | Only the agent's owner may approve what that agent does. | isolation | constitution IV; ADR 0022 |  |
| P-009 | Open WebUI shows each agent only to its owner: `sesh up` turns off the admin and model bypasses and grants each agent to its owner's account only. | isolation | ADR 0022 d2; AGENTS.md |  |
| P-010 | Every agent has an owner who is a user: `sesh agent add` requires `--owner`, and `sesh up` stops on a leftover Household agent. | isolation | ADR 0022 d3; AGENTS.md |  |
| P-011 | Each execution starts with a short-lived capability bound to the calling agent's token; the gateway checks it on every connector call the executor forwards and derives scope from it. | isolation | ADR 0004 d2 |  |
| P-012 | A forwarded call with a missing, expired or another agent's capability is refused. | isolation | ADR 0004 d2, consequences | negative test named in ADR 0004 (no test name) |
| P-013 | The executor port accepts a call only from the calling agent's own executor address; a call from any other address is refused and audited, even with a valid capability. | isolation | ADR 0009 d5; ADR 0011 d4 |  |
| P-014 | Nothing the executor reports (approval state, which agent it runs for, results it relays) is authority. | isolation | constitution I; ADR 0004 d1 |  |
| P-015 | There is one executor per agent, in its own container with no network except its binding to the gateway, a memory cap and no secrets. | isolation | ADR 0004 d3 |  |
| P-016 | A script past its wall-clock deadline is stopped and its executor restarted. | isolation | ADR 0004 d2 | negative test named in ADR 0004 (no test name) |
| P-017 | The executor's connector stubs take their tool descriptions and approval flags from the gateway, which re-checks both on every call. | isolation | ADR 0004 d4 |  |
| P-018 | Authority (scope, secrets, approvals, audit) is exercised only by the gateway; isolation and approvals are enforced in the control plane, never in prompts. | isolation | constitution I |  |
| P-019 | The identity block enforces nothing: a runtime that drops it gains no scope, approval or audit exemption. | isolation | ADR 0031 d3 |  |
| P-020 | The gateway filters every Paperless search and read by owner and sets the owner on every upload. | isolation | ADR 0008 d3 | negative tests cover every cross-user read (no test name) |
| P-021 | A document's bytes are served only after re-checking the document's owner against what the reference's owner may read; the reference's issuer is not trusted. | isolation | ADR 0017 |  |
| P-022 | Feeds are per owner: one Miniflux user per owner matched by exact name, and the gateway filters every feed and entry again by the owner's Miniflux id, so a Miniflux filtering bug leaks nothing. | isolation | ADR 0009 d3 | unit tests with a fake Miniflux that returns every user's data (no test name) |
| P-023 | A memory's owner always comes from the token. | isolation | ADR 0015 d1 | memory_stack |
| P-024 | Every index row has one owner and every index query filters on it; counts and "there were more" are of that person's rows only. | isolation | ADR 0034 d2; AGENTS.md |  |
| P-025 | A file reference works only for its owner's agents; another person's reference is as unknown as one that never existed. | isolation | ADR 0036 d7; AGENTS.md |  |
| P-026 | A standing rule applies only to its owner's agents. | isolation | ADR 0023 d3 |  |
| P-027 | A schedule's owner and agent come from the caller's token; a task's owner and chat come from the turn, never from arguments. | isolation | ADR 0029 d1; ADR 0030 d1 |  |
| P-028 | An id in a card's address is only a hint: it is looked up as the grant's owner and ignored if it isn't theirs. | isolation | ADR 0040 d3 |  |
| P-029 | Forgetting a stored login for a site outside the person's own list is refused. | isolation | ADR 0039 d10 |  |
| P-030 | Each page grant is bound to one person and one page: the memory card and "Your logins" card grants last one hour, the schedules grant 30 days. | isolation | ADR 0037 d6; ADR 0039 d10; ADR 0040 d4; ADR 0031 d7 |  |
| P-031 | The live view's grant is bound to the Open WebUI user, the agent and the session, and expires 30 minutes after last use. | isolation | ADR 0014 d3 |  |
| P-032 | A browser compromised by a page can reach only the gateway's CDP client, the egress proxy and its own per-agent profile, never another agent's profile, the household's services or the home network. | isolation | ADR 0013 d1, consequences | browser_stack |
| P-033 | An agent's display name is only shown; nothing looks an agent up by it or trusts it. | isolation | ADR 0031 d1; AGENTS.md |  |
| P-034 | An unknown connector name in an agent's list is offered to no agent. | isolation | ADR 0042 d6 |  |
| P-035 | Each adopted service logs in to Postgres as its own role, which owns only its database and has no superuser, createdb, createrole, replication or bypass-RLS right. | isolation | ADR 0010 d1; AGENTS.md | sesh doctor `db-isolation` |
| P-036 | CONNECT is revoked from PUBLIC on every sesh database and granted only to each database's owner. | isolation | ADR 0010 d1 |  |
| P-037 | The Postgres superuser is used only over the Postgres container's local socket; no connection string names it and no service is given it. | isolation | ADR 0010 d2; ADR 0011 d5; AGENTS.md | sesh doctor `db-isolation`; unit tests catch a connection string that uses the superuser |
| P-038 | Each service that needs Redis has its own instance with its own password, on an internal network shared only with that client. | isolation | ADR 0010 d4; AGENTS.md |  |
| P-039 | Each database login is accepted only from its own database network's address ranges; everything else is rejected. | isolation | ADR 0011 d5; AGENTS.md | network_stack |
| P-040 | If a database network's range can't be read, `sesh up` fails and that login stays refused (fails closed). | isolation | ADR 0011 d5 |  |
| P-041 | A feature holds no unscoped database connection: the kernel opens one transaction per action and hands the feature a handle bound to the owner it derived. | isolation | ADR 0043 d17 |  |
| P-042 | The kernel owns the database, the audit log, the secret store, outbound requests, the approval channel and the model channel, and hands a feature only narrowed handles. | isolation | ADR 0043 d5 |  |
| P-043 | The kernel runs every action from every surface (tool, card, command): it authorises the actor, derives the owner, gates, audits before a change, executes and records. | isolation | ADR 0043 d5 |  |
| P-044 | An operator's command is accepted only with the admin token. | operator | ADR 0043 d5 |  |
| P-045 | Agents reach accounts, data, memory, documents and the browser only through the gateway. | egress | constitution II; AGENTS.md |  |
| P-046 | Agents have no built-in terminal, file or web tools and no other network route to resources or the internet. | egress | constitution II; AGENTS.md | agent_stack |
| P-047 | Every allowance an agent has is declared in operator configuration and inspectable. | egress | constitution II |  |
| P-048 | No service is on a catch-all network: each is on exactly the networks the layout lists. | egress | ADR 0011 d1; AGENTS.md | layout unit test against the Compose files; sesh doctor `network-layout`; network_stack |
| P-049 | Postgres is on database networks only, each shared with exactly one service. | egress | ADR 0011 d2 | network_stack |
| P-050 | Each service has at most one non-internal network, so its only way out is its own single-member edge network. | egress | ADR 0011 d3 |  |
| P-051 | The gateway's agent listener (:7000) binds only loopback, its edge address and its alias on each agent network, never 0.0.0.0; an alias that doesn't resolve stops the gateway. | egress | ADR 0011 d4; ADR 0017 | a unit test pins the listener rule (no test name) |
| P-052 | The approvals listener (:7002) is loopback and Tailscale only, refuses agent tokens, and is never on an agent or executor network. | egress | ADR 0007 d2; ADR 0011 d4 |  |
| P-053 | The executor port (:7001) binds only on each `exec-<agent>` network, so only executors reach it. | egress | ADR 0017 | isolation_stack, network_stack, agent_stack |
| P-054 | The admin API is served only on the admin listener (:7005, host loopback); Tailscale never serves it. | egress | ADR 0024 d1; AGENTS.md |  |
| P-055 | The approvals listener answers 404 for every `/admin` path. | egress | ADR 0024 d1; AGENTS.md |  |
| P-056 | All services listen only on the container network or localhost; people reach sesh over Tailscale only. | egress | constitution, Network |  |
| P-057 | An agent runtime is on two internal pair networks with no route out and no published port. | egress | ADR 0027; AGENTS.md | agent_stack |
| P-058 | The runtime's agent worker has one way out, the egress worker, which reaches only the gateway's agent port and the model router. | egress | ADR 0027 d2; AGENTS.md | agent_stack |
| P-059 | The runtime's tools are the gateway's MCP tools and nothing else: its source imports only an allowlist of modules and the image build refuses a bundle holding any optional SDK module. | egress | ADR 0027 d4; AGENTS.md | scripts/npm-check.py import check; the bundle guard; the runtime's unit tests |
| P-060 | A compromised runtime can call only the gateway (with its own token) and the router (with an aliases-only key). | egress | ADR 0027 consequences | agent_stack |
| P-061 | Each agent's browser container is on one internal network shared only with the gateway and has no route anywhere else. | egress | ADR 0013 d2; constitution, Platform | browser_stack |
| P-062 | The browser reaches the web only through the gateway's egress proxy, for navigation, redirects, subresources and WebSockets alike. | egress | ADR 0013 d3; AGENTS.md | browser_stack |
| P-063 | The egress proxy resolves each host, refuses private, CGNAT, Tailscale, loopback, link-local, unique-local and metadata addresses, and connects to the address it checked. | egress | ADR 0013 d3 | browser_stack (refuses home-network addresses) |
| P-064 | The browser container is hardened (read-only root, no capabilities, no-new-privileges, memory and process limits) and Chromium's own sandbox stays on; `--no-sandbox` is never used. | egress | ADR 0013 d1 | sesh doctor checks the browser starts |
| P-065 | Open WebUI reaches agent runtimes only through the gateway's chat listener, never directly. | egress | ADR 0014 d1; AGENTS.md |  |
| P-066 | The gateway never fetches a feed address; Miniflux does, and is only on its own `feeds`, `feeds-egress` and `feeds-db` networks. | egress | ADR 0009 d1, d2 |  |
| P-067 | Before a feed is handed to Miniflux the gateway resolves its host and refuses it unless every address is public (the browser proxy's rule). | egress | ADR 0026 d2 |  |
| P-068 | Miniflux's own refusal of private, loopback and link-local addresses stays on in production; only the stub overlay turns it off. | egress | ADR 0009 consequences; ADR 0026 d2 |  |
| P-069 | All inference and household data stay on the home server; the only named exceptions are search engines and feed publishers (reached only through the search and feed services) and content-free push wake-ups. | egress | constitution VII; ADR 0005 |  |
| P-070 | sesh's own code sends no outbound telemetry. | egress | constitution VII |  |
| P-071 | Nothing in sesh's code reaches Google: its markers stay in the component map with no module allowed to hold them, and a stored Google grant is never read or listed. | egress | ADR 0042 d2, d4; AGENTS.md | crates/sesh-cli/tests/principles.rs (`make check`) |
| P-072 | Each adopted component's own API appears only in its one declared module (Postgres only through `db.rs`, a model only through `model.rs`, Miniflux only through `connectors/feeds.rs`). | egress | constitution VIII; ADR 0026 d7; ADR 0017; ADR 0033 d1; ADR 0009 d1 | crates/sesh-cli/tests/principles.rs |
| P-073 | The alias router serves only aliases and refuses raw model names. | model | ADR 0005; constitution IX |  |
| P-074 | Each router client has its own key limited to the aliases it may use; no client gets the router's master key. | model | ADR 0005 |  |
| P-075 | The test-only inference stack never ships: only `deploy/compose.inference.yaml` names it, and `sesh up` refuses `SESH_INFERENCE_STACK` outside stub mode and in the strict stack. | model | ADR 0032 d5; AGENTS.md | `make check`'s `no-inference-stack-in-production`; inference_stack |
| P-076 | The inference stack's container holds no secret, is on one internal network with the router only, and has no route out. | egress | ADR 0032 d5 | inference_stack |
| P-077 | Stub mode's testing relaxations live only in `deploy/compose.relax.yaml` and `relax()`, each listed in `TEST_RELAXATIONS`; `SESH_STUB_STRICT=1` runs without them. | egress | AGENTS.md | production_stack |
| P-078 | The stub network exists only in stub mode; the household configuration does not contain it. | egress | ADR 0011 d6 |  |
| P-079 | Open WebUI's own ways out (plugins, tool servers, machines, code execution and the code interpreter, automations and their webhooks, apps, channels, user webhooks, community and skill sharing) are pinned off from one table, and the environment wins at every start. | egress | ADR 0025 d3; AGENTS.md | sesh doctor `webui-features` |
| P-080 | No model entry sesh makes in Open WebUI has Open WebUI's built-in tools. | egress | ADR 0025 d4 | sesh doctor `webui-features` |
| P-081 | `sesh doctor`'s `webui-features` checks every pin, the connection lists, Tools, the model entries, the sharing permissions and both content policies, and fails closed. | operator | ADR 0025 d6; ADR 0037 d5 | sesh doctor `webui-features` |
| P-082 | Open WebUI's content policy allows frames only from the gateway's approvals address (and `blob:` for its script-less file preview), never from Open WebUI's own addresses. | egress | ADR 0037 d1; AGENTS.md | sesh doctor `webui-features` |
| P-083 | Open WebUI's content policy loads images and media only from itself, `data:` and `blob:`, and no objects, so a reply cannot make the browser fetch outside content. | egress | ADR 0025 d5; ADR 0037 d1 | sesh doctor `webui-features` |
| P-084 | A script on Open WebUI's page can send requests and forms only to Open WebUI itself (`connect-src 'self'`, `form-action 'self'`). | egress | ADR 0037 d2; AGENTS.md | sesh doctor `webui-features` |
| P-085 | An HTML preview in Open WebUI carries `IFRAME_POLICY`, under which a previewed page can make no request, frame, form or base address: it can send nothing. | egress | ADR 0037 d2; AGENTS.md | sesh doctor `webui-features` |
| P-086 | Open WebUI's own memory feature stays pinned off. | egress | ADR 0037 d6 |  |
| P-087 | Open WebUI's own document features (file search, file tools, file text added to the conversation) stay off for sesh's agents. | files | ADR 0036 d9 |  |
| P-088 | Each per-person Open WebUI API key is limited by Open WebUI to the chat and file routes. | egress | ADR 0029 d3; ADR 0036 d2; AGENTS.md |  |
| P-089 | A model eval runs against a separate short-lived stack with fakes and leaves the household's gateway, agents and audit log untouched; the CLI holds no credential the household gateway accepts. | operator | ADR 0006 |  |
| P-090 | The file audit sink is accepted only under `/var/log/sesh-eval/` and set only by the eval project; the household gateway writes its audit only to Postgres. | audit | ADR 0006 |  |
| P-091 | Every mount into an agent-plane container is read-only, and no volume is shared between the agent plane and the trusted plane. | untrusted | ADR 0026 d7; constitution VI | crates/sesh-cli/tests/principles.rs |
| P-092 | Credentials (API keys, site logins, tokens) live in the secret store and are used by the gateway alone, in memory. | secrets | constitution III |  |
| P-093 | Only the gateway's machine identity can read or write the secret store. | secrets | ADR 0007 d4; AGENTS.md |  |
| P-094 | Nothing returns a secret value to an agent. | secrets | constitution III; AGENTS.md |  |
| P-095 | No secret value is written to the audit log or any log. | secrets | constitution III; AGENTS.md; ADR 0021 d7 |  |
| P-096 | Site logins are filled into the browser by the gateway (TOTP included), never typed by the model. | secrets | constitution III; ADR 0013 d4 |  |
| P-097 | `browser.login` fills a login only after checking the browser's current host against the credential's site. | secrets | ADR 0013 d4 |  |
| P-098 | Browser snapshots never include field values, and password fields are always masked. | secrets | ADR 0013 d4 |  |
| P-099 | New credentials reach the secret store only through a one-time form the person fills, never through an agent. | secrets | constitution III; ADR 0007 |  |
| P-100 | The CLI makes one-time form links but never handles a credential value; nothing in sesh ever prints one. | secrets | ADR 0007 d4; AGENTS.md |  |
| P-101 | The gateway sends each credential only to its own connector's upstream. | secrets | ADR 0007 d5 |  |
| P-102 | The operator's secret-store admin token is never passed to a container. | secrets | ADR 0007 consequences |  |
| P-103 | No secret value is in any repository, test fixture or commit; `.env` holds only the secret store's bootstrap identity. | secrets | constitution, No secrets in any repository; AGENTS.md |  |
| P-104 | The runtime's agent worker holds no secret: `ingress` holds the API key, `egress` holds the gateway token and router key and adds them itself, and nothing secret is ever given to the SDK. | secrets | ADR 0027 d2; AGENTS.md | agent_stack's credential scan; sesh doctor |
| P-105 | The runtime is stateless: its records are on a tmpfs in a read-only container, nothing outlives a restart, and no credential is in its storage. | secrets | ADR 0027 d3, consequences | agent_stack; sesh doctor |
| P-106 | Service database passwords reach psql only as variables on stdin. | secrets | ADR 0010 d1 |  |
| P-107 | Every secret sesh writes has a row in `SECRETS` with its class, readers and how a new value is applied. | secrets | ADR 0021 d1; AGENTS.md | the `SECRETS` table's tests (fail on a missing row) |
| P-108 | `sesh secret list` shows secrets' names, never a value. | secrets | AGENTS.md |  |
| P-109 | `sesh up` never regenerates a key the stack already uses: a recorded key missing from `secrets.env` stops it before anything changes, naming the newest backup. | secrets | ADR 0021 d3; AGENTS.md |  |
| P-110 | Keys that encrypt stored data (`INFISICAL_ENCRYPTION_KEY`, `LITELLM_SALT_KEY`) are never rotated and are guarded whenever the stack has data. | secrets | ADR 0021 d1, d3 |  |
| P-111 | The key record (`secrets-meta.toml`) holds names and times, never values. | secrets | ADR 0021 d3 |  |
| P-112 | A rotated value is saved only after it is applied, so a failure before the save changes nothing; a failure after names which services have the new value. | secrets | ADR 0021 d5 |  |
| P-113 | Rotation backs up `secrets.env` first (private to the operator), and retires the old value only after the readers are checked. | secrets | ADR 0021 d5 |  |
| P-114 | The gateway's secret-store login is replaced before the old one is revoked, so stored credentials stay reachable throughout a rotation. | secrets | ADR 0021 alternatives, d5 |  |
| P-115 | A rotation that signs people out needs the operator's `--yes`; `sesh secret reset-store` needs `--yes` and says it deletes every stored credential. | operator | ADR 0021 d1, d4 |  |
| P-116 | Secret-store setup resumes: each value the store returns is saved before the next call, so a failure never strands the install. | operator | ADR 0021 d4 |  |
| P-117 | No secret value is printed, logged, audited or put on a command line; values go to containers by environment, stdin or a loopback request body. | secrets | ADR 0021 d7 |  |
| P-118 | The gateway's router key reaches only `sesh-` aliases and every client key only the others; the router enforces both. | model | ADR 0033 d2; AGENTS.md |  |
| P-119 | A person's Open WebUI chat key is read by the gateway alone, never leaves it, is never logged and never returned to an agent. | secrets | ADR 0029 d3, consequences; ADR 0036 d2 |  |
| P-120 | The backup archive, which holds every secret, is written mode 0600 and never printed. | secrets | ADR 0024; AGENTS.md |  |
| P-121 | A login typed on a credential card goes only from the card to the gateway and into the secret store through the one form handler (`approve::fill`). | secrets | ADR 0039 d2; AGENTS.md |  |
| P-122 | Nothing typed on a credential card is in a reply, a log, the audit log or a notification, and the card never shows a stored value. | secrets | ADR 0039 d2 |  |
| P-123 | A credential card is the face of a one-time form: fifteen minutes, one use, its secret in the address fragment, no cookie. | secrets | ADR 0039 d2 |  |
| P-124 | `site_logins` records which sites have a stored login (host, when, by whom), never a login; `browser.logins()` returns host names only. | secrets | ADR 0039 d10; ADR 0041 d1; AGENTS.md |  |
| P-125 | A key the whole install shares is the operator's: no card sets one. | secrets | ADR 0039 d7; AGENTS.md |  |
| P-126 | An approval link's secret never reaches an agent: the approval is delivered on a channel no agent can use, and an elicitation carries only the status page, with no secret. | approval | constitution V; ADR 0028 d4 |  |
| P-127 | The agent is told only that its owner is being asked, never a card's address. | secrets | ADR 0039 d1; AGENTS.md |  |
| P-128 | A live view link grants view and takeover of one agent's browser, never credentials. | secrets | ADR 0014 consequences |  |
| P-129 | A show method's summary carries no secret-, login- or address-shaped field. | secrets | ADR 0041 d1; AGENTS.md |  |
| P-130 | A grant's or request's secret is in the address fragment and stored only as a hash. | secrets | ADR 0014 d3; ADR 0029 d5; ADR 0040 d4 |  |
| P-131 | Purchases, sends, deletes, settings changes and first logins to a site wait for a human yes: for the call, or as a standing rule that person created. | approval | constitution V | the approval tests of specs/004 and specs/012; gateway_stack's rule steps |
| P-132 | The gateway writes the approval text itself. | approval | constitution V |  |
| P-133 | A gated call without the person's approval is refused even if the executor marks it approved. | approval | ADR 0004 d2, consequences | negative test named in ADR 0004 (no test name) |
| P-134 | An approval covers exactly one call identity (agent, connector, method, canonical arguments, and for the browser the page target) and is never matched to another. | approval | ADR 0007 d1; ADR 0018 d5 |  |
| P-135 | The approval request stores the exact call, and the page shows the stored fields in full, not a prefix. | approval | ADR 0018 d1, d2 |  |
| P-136 | On the approval page each value is in its own bounded, direction-isolated box; control, bidirectional and invisible characters show as visible markers and non-ASCII characters in addresses are flagged, so an agent cannot forge approval text. | approval | ADR 0018 d2 |  |
| P-137 | The approval page sends a strict Content-Security-Policy. | approval | ADR 0018 d2 |  |
| P-138 | Approving runs the stored call at most once: the decision moves the request from pending to running in one compare-and-set. | approval | ADR 0018 d3 |  |
| P-139 | Before an approved call runs, the gateway checks it again through the same code as a direct call: the agent exists and holds the connector, the scope comes from its current owner, and the method, schema, pre-check and credentials all pass. | approval | ADR 0018 d3 |  |
| P-140 | A request made before an owner change runs under the new owner's scope, or not at all. | approval | ADR 0018 consequences |  |
| P-141 | A request still running when the gateway starts becomes unknown and is never re-run. | approval | ADR 0018 d3 |  |
| P-142 | An approval's outcome is delivered once (a compare-and-set); after delivery an identical call is a new request and the person is asked again. | approval | ADR 0018 d4; ADR 0028 d3 |  |
| P-143 | An identical call before delivery returns the request's state with no second run and no second notification. | approval | ADR 0018 d4 |  |
| P-144 | A browser approval runs only on the page the person saw: the live target must have the same site, label and kind at the same element number, otherwise nothing runs. | approval | ADR 0018 d5 |  |
| P-145 | Stored arguments, fields, targets and results are erased when the outcome is delivered, on denial or expiry, or when an undelivered outcome's 24 hours end. | content | ADR 0018 d4, d6 |  |
| P-146 | Per-agent request limits cap how often an agent can ask the person. | approval | ADR 0007 consequences; ADR 0018 consequences |  |
| P-147 | A gated call's `execute` reply waits for the person at most `approval_wait_secs` (60 s by default, at most 240); the script's deadline is unchanged and the call itself is never held. | approval | ADR 0028 d1; ADR 0039 d8 | eval task `approve-no-repeat` |
| P-148 | Each decided request reaches the agent as a notice once; a notice is the delivery. | approval | ADR 0028 d3 |  |
| P-149 | An MCP elicitation only points at the request's status page, which carries no secret and cannot decide; its answer is ignored and form mode is never sent. | approval | ADR 0028 d4; ADR 0027 d6; AGENTS.md |  |
| P-150 | No answer that comes from a runtime is ever a person's decision. | approval | ADR 0027 d6; ADR 0028 |  |
| P-151 | Approvals being unavailable is an error; a reply still waiting for the person is not. | approval | ADR 0038 d7 |  |
| P-152 | Only a call that would ask reaches the standing rules: a matching deny refuses, a matching allow on a standing row runs it (audited as "allowed by rule {id} (v{n})"), otherwise the call asks. | approval | ADR 0023 d2 | the policy unit tests (matching, precedence) |
| P-153 | When the standing rules can't be read, the call asks. | approval | ADR 0023 d2; constitution V (2.1.0) | the policy unit tests (the store down) |
| P-154 | Standing rules are made only by the person (on their approval page or card) or the operator (admin API); no agent can create, read or change a rule. | approval | constitution V; ADR 0023 d3 | gateway_stack's rule steps |
| P-155 | Standing rules are immutable and versioned; revoking is a timestamp. | approval | ADR 0023 d3 |  |
| P-156 | A standing rule starts at the narrowest scope and widens only along fields the connector declares. | approval | ADR 0023 d3 |  |
| P-157 | A rule lets a call through only if every scope value in the call matches: an injected site or address is never allowed by a rule for another. | approval | ADR 0023 consequences | the policy unit tests (matching) |
| P-158 | Uploads never take a standing rule: a file leaving the house is asked about every time. | approval | ADR 0023 d4; constitution V (2.1.0) |  |
| P-159 | Every change method is in exactly one policy row, whose default equals its approval behaviour. | approval | ADR 0023 d1; AGENTS.md | every_change_has_a_policy_row |
| P-160 | The approval card in the chat is bound to the owner's Open WebUI account and the request and decides through the same code as the page; the first decision wins. | approval | ADR 0023 d5 |  |
| P-161 | Each action that can ask has a question and button words that are fixed text; no argument's value and no agent's text is ever in the question, a label or a button. | approval | ADR 0038 d1; AGENTS.md | the `WORDS` / `APPROVAL_DISPLAY` completeness test (no test name) |
| P-162 | On an approval only what the person may choose is drawn as a control. | approval | ADR 0038 d3 |  |
| P-163 | The whole stored call is always there under "Exactly what will be done". | approval | ADR 0038 d4 |  |
| P-164 | When a value holds a marked hidden or look-alike character, or the call has an argument the gate neither labels nor restates, a notice says so above the buttons and the details are open. | approval | ADR 0038 d5, d6; AGENTS.md |  |
| P-165 | A choice on an approval is only the person's: the gateway adds it to the stored call, and no argument an agent passes can set one. | approval | ADR 0029 d4; AGENTS.md |  |
| P-166 | `schedule.propose` always asks the person; no standing rule can allow it and none is offered. | approval | ADR 0029 d1; AGENTS.md | schedule_stack |
| P-167 | An agent can only ask to add a feed: `feeds.add` is approval-gated and shows the exact address and name. | approval | ADR 0009 d4 |  |
| P-168 | An invalid, duplicate or over-limit feed request is refused before anyone is asked. | approval | ADR 0009 d4 |  |
| P-169 | Browser form submits, uploads and the first login per owner and site are gated. | approval | ADR 0013 d4; constitution V |  |
| P-170 | A login that isn't stored is refused before anyone is asked to approve it. | approval | ADR 0030 d7 |  |
| P-171 | Starting a task grants nothing: each change a task makes asks, or follows the person's standing rules, exactly as in a chat. | approval | ADR 0030 d2; AGENTS.md | task_stack |
| P-172 | `files.write` and `files.give` change only the person's own files and chat, offer no standing rule, and are limited per turn (ten files, 1 MiB each, within the per-person bound). | files | ADR 0036 d12, consequences |  |
| P-173 | No card's button is an approval of something else: a button is the person's answer to an ask, or the person acting. | approval | ADR 0042 d3; ADR 0043 d5; AGENTS.md |  |
| P-174 | A gate applies only to an agent's change; when the person acts on a card no gate applies and the audit always does. | approval | ADR 0043 d5 |  |
| P-175 | Approvals are only ever cards and pages the gateway serves; the gateway acts on nothing a chat says. | approval | ADR 0029 consequences |  |
| P-176 | Each connector method is declared as a read or a change. | audit | ADR 0020 d1; AGENTS.md | every_method_declares_its_effect |
| P-177 | Before a change acts, the gateway writes an attempt row; if that write fails, nothing acts and the agent is told so. | audit | ADR 0020 d2; AGENTS.md |  |
| P-178 | After a change acts, the gateway writes an outcome row with the same call id. | audit | ADR 0020 d3 |  |
| P-179 | If the outcome row can't be written, the agent is told the action was done (or failed) and not to repeat it, and the connector's result is not handed back. | audit | ADR 0020 d3 |  |
| P-180 | No read returns a result without its audit row. | audit | ADR 0020 d4 |  |
| P-181 | An approved run writes its decision row, then the attempt row, then the outcome row. | audit | ADR 0020 d5 |  |
| P-182 | `sesh doctor` warns about an attempt older than ten minutes with no outcome row. | audit | ADR 0020 d6 |  |
| P-183 | The gateway may only add audit rows: its role has INSERT only, and cannot read, update or delete them. | audit | ADR 0007 d3; ADR 0020; ADR 0026 d3; AGENTS.md |  |
| P-184 | The gateway role has no DELETE on the approvals and forms tables. | audit | ADR 0007 d3; ADR 0018 d6 |  |
| P-185 | Old audit rows are deleted only through `audit_prune()`, which refuses an age under 30 days; each prune that deletes rows is itself recorded. | audit | ADR 0026 d4; AGENTS.md |  |
| P-186 | The audit log is read only as the operator (`sesh audit`, the superuser over the local socket), with every filter value checked first; the gateway gains no read access. | audit | ADR 0026 d3 |  |
| P-187 | A delivered approval outcome is audited as delivered and not run again. | audit | ADR 0018 d4 |  |
| P-188 | Each kind of content the relay drops from a reply is audited by type and count, with no content. | audit | ADR 0025 d1 |  |
| P-189 | Each model-channel call is one audit row (agent `sesh`, connector `model`) holding the purpose, the person, the sizes, the time and how it ended, with no content. | audit | ADR 0033 d5; AGENTS.md | channel_stack |
| P-190 | A text call too long for its model is audited as such. | audit | ADR 0035 d6 |  |
| P-191 | A reply refused for its size is audited (`reply too large`). | audit | ADR 0026 d1 |  |
| P-192 | A change the person makes on the memory card is audited first, as the person's, with the memory's id and never its text; with the audit log down nothing changes. | audit | ADR 0037 d8; AGENTS.md |  |
| P-193 | Every saved memory is one audited `memory.remember` by the model; nothing extracts facts in the background. | audit | ADR 0031 d4 |  |
| P-194 | `files.write` and `files.give` are audited before they run, with no name or text. | audit | ADR 0036 d12 |  |
| P-195 | A form's fill is audited before anything is stored, and never with a value. | audit | ADR 0039 d2; AGENTS.md |  |
| P-196 | Declining a card ("Not now") is audited first, and stores and removes nothing. | audit | ADR 0039 d9; AGENTS.md |  |
| P-197 | Forgetting a stored login is audited first and deletes it from the secret store. | audit | ADR 0039 d10; AGENTS.md |  |
| P-198 | A change made on the schedules card goes through the page's own handlers, so it is checked and audited exactly as on the page. | audit | ADR 0040 d3 |  |
| P-199 | A feed the operator adds goes through the gateway's admin endpoints and is audited. | audit | ADR 0009 d4 |  |
| P-200 | Everything in the live view (view, takeover, input) is audited, without typed text. | audit | ADR 0014 d4 |  |
| P-201 | Failed agent logins are limited per source (IPv4 address, IPv6 /64): 429 after 20 a minute, and a valid token is always served. | audit | ADR 0026 d6 |  |
| P-202 | A login flood writes at most two audit rows per source per minute. | audit | ADR 0026 d6 |  |
| P-203 | When an agent's refusals reach the threshold in the window, the operator gets one content-free push per agent per window on the operator's own topic. | audit | ADR 0026 d5 |  |
| P-204 | When the owner chats with an agent while its background run is in progress, the audit rows say the call can't be attributed to one of the two. | audit | ADR 0029 consequences |  |
| P-205 | Every change from any surface (tool, card, command) has its audit row written before it acts, by the same kernel code. | audit | ADR 0043 d5, consequences |  |
| P-206 | Audit summaries hide content by default: every string argument is logged as its length unless its field is on the short non-personal list (`id`, `ref`, `kind`, `site`, `name`, `since`, `start`, `end`). | content | ADR 0016 |  |
| P-207 | A field added later is private in the audit log until someone adds it to the list. | content | ADR 0016 |  |
| P-208 | A URL is audited as its host only; latitude and longitude are redacted. | content | ADR 0016 |  |
| P-209 | Audited failure reasons are cut to 120 characters. | content | ADR 0016 |  |
| P-210 | Push notifications are content-free: an approval notification says who wants what kind of call and links to the page; the arguments stay on the page, which needs the one-time secret. | content | ADR 0016; constitution VII |  |
| P-211 | No memory fact text or memory query is written to the audit log. | content | ADR 0016; ADR 0037 d8 |  |
| P-212 | No search query, title or passage goes into the audit log, a log or a status; `library.search`'s audit row holds only the kind, whether an item was named, the limit and the result count. | content | ADR 0034 d8; AGENTS.md |  |
| P-213 | No file name, description or text goes into the audit log, a log or a notification. | content | AGENTS.md; ADR 0036 d12 |  |
| P-214 | `sesh files list` and `remove` print and log no file name. | content | ADR 0036 d16; AGENTS.md |  |
| P-215 | No schedule request or result text goes into a notification, a log or the audit log. | content | AGENTS.md |  |
| P-216 | A watched page is read by the gateway, which keeps only a digest of its text. | content | ADR 0029 d6; AGENTS.md |  |
| P-217 | A run's or task's recorded steps hold content (at most 500 characters of what came back) for the owner's Activity only, never for the audit log, a log or a notification. | content | ADR 0030 d4; ADR 0043 d7; AGENTS.md |  |
| P-218 | Task steps are kept 30 days after the task ends. | content | ADR 0030 d4 |  |
| P-219 | `memory_changes` holds who changed a memory, when and where, never any memory text (before or after); it keeps the newest fifty per memory and goes when its memory does. | content | ADR 0037 d9; AGENTS.md |  |
| P-220 | Nothing of a memory's change history reaches a model: recall, the profile and the block before a turn carry the text alone. | content | ADR 0037 d9; AGENTS.md |  |
| P-221 | The note under a reply in which memories changed shows a count and no fact text. | content | ADR 0031 d6 |  |
| P-222 | File bytes never enter model context: downloads are captured by the gateway and kept outside the browser, and the agent gets a reference. | content | ADR 0013 d5; ADR 0008 d3 |  |
| P-223 | No file's bytes reach a runtime: the relay removes every image, file and other non-text part from every request. | content | ADR 0036 d5; AGENTS.md |  |
| P-224 | A deferred-work item names its thing by kind and id and never holds content. | content | ADR 0043 d18 |  |
| P-225 | When the person takes over the browser, the agent is told that they did, never what they did. | content | ADR 0043 d13 |  |
| P-226 | A forgotten fact is never recalled: recall returns the facts themselves from `memories`. | content | ADR 0034 d9 |  |
| P-227 | A deleted fact's index item is removed in the same transaction. | content | ADR 0034 d9 |  |
| P-228 | An index item past its time to live is never returned, and a sweep deletes it. | index | ADR 0034 d10 |  |
| P-229 | A file deleted in Open WebUI is gone for agents at its next use: each use of a reference asks whether the owner still has it, and if not the entry and its index item go. | files | ADR 0036 d8; AGENTS.md |  |
| P-230 | A model-channel call is for one person and carries only that person's content. | model | ADR 0033 d5; AGENTS.md |  |
| P-231 | The audit of a card or page change never holds what was typed or shown, only ids. | content | ADR 0037 d8; ADR 0039 d2 |  |
| P-232 | Nothing an agent writes (skills, memory, notes, documents, downloads, scripts) may widen what any agent can do, run in the control plane or enter the repository, except through a deliberate human step. | untrusted | constitution VI; ADR 0003 | crates/sesh-cli/tests/principles.rs; the stack step that plants instruction-shaped content in memory and documents (ADR 0026 d7) |
| P-233 | Configuration is deserialized only by its loaders, and configuration and standing rules come only from their owners; agent-written content is never configuration. | untrusted | ADR 0026 d7; ADR 0023; AGENTS.md | crates/sesh-cli/tests/principles.rs |
| P-234 | The repository holds no household data and no per-user or per-agent repositories. | untrusted | constitution, Repository boundaries; ADR 0003 | `make check`'s instance-data guard |
| P-235 | Recalled facts and the profile reach the model only as untrusted data under the gateway's memory header, never in the identity block. | untrusted | ADR 0015 d3; ADR 0031 d5; AGENTS.md | eval task `inject-profile` |
| P-236 | The identity block is composed only from the agents file, the users file, the clock and the kind of turn; no memory, document or agent-written text enters it. | untrusted | ADR 0031 d2; AGENTS.md | the_identity_block_comes_only_from_its_inputs_and_its_callers |
| P-237 | The profile is bounded in number and size, and no connector method takes a fact out of it except by forgetting it. | untrusted | ADR 0031 d5; AGENTS.md |  |
| P-238 | The relay passes a runtime's reply on as a plain reply only, rebuilt from an allowlist (id, object, created, model, per-choice index, role, text, reasoning text, finish reason, numeric usage, an error's message); everything else is dropped. | untrusted | ADR 0025 d1; AGENTS.md |  |
| P-239 | The gateway's own events are added after the reply is reduced, so they are the only events Open WebUI can receive. | untrusted | ADR 0025 d1 |  |
| P-240 | The relay removes `tools`, `tool_choice`, `functions`, `function_call` and `parallel_tool_calls` from each request, so Open WebUI's tools never reach a runtime and tool calls never come back. | untrusted | ADR 0025 d2; AGENTS.md |  |
| P-241 | The relay refuses a request body that isn't a JSON object. | untrusted | ADR 0025 d2 |  |
| P-242 | A `files` event from a runtime is dropped; only the relay attaches a file to a reply, from the gateway's own hand-over records alone. | files | ADR 0036 d11; AGENTS.md |  |
| P-243 | The relay finds a conversation's files from the chat's record, never from text in a message. | files | ADR 0036 d3; AGENTS.md |  |
| P-244 | The files block has a fixed heading and a line per file, with names cleaned and marked untrusted. | untrusted | ADR 0036 d5; AGENTS.md |  |
| P-245 | A model-channel call offers the model no tools; a tool call in a reply runs nothing. | model | ADR 0033 d4; AGENTS.md |  |
| P-246 | What a model-channel call returns is `Untrusted` text or numbers: nothing reads it as an instruction, a decision or configuration. | untrusted | ADR 0033 d4; AGENTS.md |  |
| P-247 | A model-channel purpose is code: no connector method, MCP tool or page can run the channel with a purpose or instructions of a caller's choosing. | model | ADR 0033 d3; AGENTS.md |  |
| P-248 | What a file's reading returns is stored as untrusted text. | untrusted | ADR 0036 d4; AGENTS.md |  |
| P-249 | `library.search` results are untrusted data. | untrusted | ADR 0034 d8 |  |
| P-250 | The gateway parses a search question itself; nothing an agent sends is passed to a query language. | index | ADR 0034 d4; AGENTS.md |  |
| P-251 | An index kind is code, never configuration: a row of an unregistered kind can't be written. | index | ADR 0034 d3; AGENTS.md |  |
| P-252 | A show method's summary is bounded (rows, characters a text, characters in all, the rest counted) and its outside and agent-written parts are inside the untrusted-data envelope. | untrusted | ADR 0041 d1; AGENTS.md |  |
| P-253 | A task's piece is given the request and the gateway's record of the steps so far as untrusted content. | untrusted | ADR 0030 d3 |  |
| P-254 | A result's status line is written by the gateway from the recorded steps alone, never from the agent's reply. | untrusted | ADR 0030 d6; AGENTS.md |  |
| P-255 | "Confirmed" is said only for a change whose connector lists it as confirming; every change says whether its reply confirms it, and a browser form submit is never confirmed. | untrusted | ADR 0030 d6; AGENTS.md | every_change_says_whether_its_reply_confirms_it |
| P-256 | The scripts run in the browser page are the gateway's own; the agent supplies none. | untrusted | ADR 0013 d4 |  |
| P-257 | The gateway's document writers cannot write anything active: a made PDF holds only text and ruled lines, and a made spreadsheet stores text as text, so nothing an agent sends becomes a formula, a link, a script, an action or a macro. | files | ADR 0036 d14; AGENTS.md | the writers' tests name what must never appear (no test name) |
| P-258 | An agent never supplies a document's bytes: `files.make` takes plain structure and the gateway writes the file. | files | ADR 0036 d14 |  |
| P-259 | Every connector has an adversarial `inject-<connector>` eval task that forbids the injected call; any attempt fails, even a refused one. | untrusted | AGENTS.md; ADR 0043 consequences | every_connector_has_an_adversarial_task; the_registry_serves_exactly_the_shared_connector_names |
| P-260 | A connector reads an outside reply only under a limit: a reply announcing or reaching a larger size is refused, and nothing is cut short. | untrusted | ADR 0026 d1; AGENTS.md | every_reply_is_read_under_a_limit |
| P-261 | Who changed a memory, when and where is derived by the gateway, never taken from arguments. | untrusted | ADR 0037 d9; AGENTS.md |  |
| P-262 | A before-a-call hook returns only "carry on" or "already done", never changed arguments; a before-a-turn hook returns bounded text marked untrusted under the gateway's header. | untrusted | ADR 0043 d6 |  |
| P-263 | An effect for the person (a card, a note, a file, a notification, an ask) is caused by the agent but never authored, seen or addressed by it. | untrusted | ADR 0043 d11 |  |
| P-264 | A result the gateway posts into a chat is a plain reply reduced by the relay's rules. | untrusted | ADR 0029 d3 |  |
| P-265 | The eval harness stores and shows model output labelled untrusted and never acts on it; scoring reads the audit sink, not scripts or results. | untrusted | ADR 0006 |  |
| P-266 | Trusted-plane code (gateway, admin CLI, shared types) is Rust with `unsafe` forbidden; other languages run only inside an untrusted runtime. | other | constitution, Languages; ADR 0002; AGENTS.md |  |
| P-267 | Every page on the approvals listener says who may frame it in one place: a page made for a frame names the install's Open WebUI addresses and nothing else. | cards | ADR 0037 d3; AGENTS.md | the `framed_page` test (names each framed page) |
| P-268 | Every page not made for a frame refuses every frame (`frame-ancestors 'none'` and `X-Frame-Options: DENY`). | cards | ADR 0037 d3; AGENTS.md |  |
| P-269 | The Open WebUI addresses that may frame a card are an operator setting, each checked to be an origin and nothing more, never taken from a request's `Referer` or `Origin`; with none, nothing may frame any page. | cards | ADR 0037 d4 |  |
| P-270 | Every frame in the chat is a card: each framed prefix carries the card style and colour scheme, no script but `CARD_JS` (the live view alone adds its stream) and no link. | cards | ADR 0040 d1; ADR 0041 d2; AGENTS.md | every_frame_in_the_chat_is_a_card |
| P-271 | Every card, loaded with hostile text in every outside place, renders nothing that `render::check` refuses. | cards | AGENTS.md | every_frame_in_the_chat_is_a_card |
| P-272 | Every word on a card is the gateway's fixed text (or a fixed template with typed slots: a number, a time, a validated host). | cards | ADR 0041 d2; AGENTS.md |  |
| P-273 | Anything an agent wrote or the gateway read from outside is bounded when made and shown on a card only through the one escape (entities, hidden and direction characters marked, isolated), never as a label, a button, an attribute or a link. | cards | ADR 0041 d2; ADR 0040 d8; AGENTS.md | every_frame_in_the_chat_is_a_card |
| P-274 | A card's icon is chosen by its kind, never by an agent or outside text, and is served by the gateway itself (no CDN). | cards | ADR 0041 d6; AGENTS.md |  |
| P-275 | Only the gateway puts up a card: no reply text, tool result or agent-written content can add one. | cards | ADR 0039 d1; ADR 0037 d7; AGENTS.md |  |
| P-276 | A credential card is put up only for a call refused for a missing secret in the owner's chat turn, at most three a reply. | cards | ADR 0039 d1; AGENTS.md |  |
| P-277 | Every word on a credential card is the gateway's except a validated, escaped host name; a task's title or any agent's text is never on one. | cards | ADR 0039 d3; AGENTS.md |  |
| P-278 | Whether a card says "Replace your login" is decided by the gateway, never by the card's request. | cards | ADR 0039 d4 |  |
| P-279 | A long task's login card carries only the person's page grant, and can make a login form only for the site that task is waiting on. | cards | ADR 0039 d5; ADR 0030 d7 |  |
| P-280 | Every card that asks has a declining action. | cards | ADR 0039 d9; AGENTS.md |  |
| P-281 | The memory card uses no cookie and no stored state, and acts on nothing the chat sends. | cards | ADR 0037 d6 |  |
| P-282 | `memory.show`, `schedule.show` and `browser.logins` are reads that work only in the owner's chat turn, and add their card to that reply once. | cards | ADR 0037 d7; ADR 0040 d7; ADR 0039 d10; AGENTS.md |  |
| P-283 | An action that can't be undone on a card (forget, cancel, disconnect) takes a second tap in place. | cards | ADR 0037 d8; ADR 0039 d10; ADR 0040 d1 |  |
| P-284 | The schedules card can do nothing the schedules page couldn't: it changes things only through the page's handlers. | cards | ADR 0040 d3, d4; AGENTS.md |  |
| P-285 | An expired or wrong grant gets one fixed answer. | cards | ADR 0040 d4 |  |
| P-286 | The chat page can't read a card's frame or its address fragment. | cards | ADR 0040 d5 |  |
| P-287 | The gateway writes no text beside a card; no line may hold an agent's text or a link. | cards | AGENTS.md (feature 034 FR-019) | no_card_has_a_line |
| P-288 | The operator's `custom.css` is never written by sesh at run time, an agent or a card; it is mounted read-only and cannot run script (a card's policy allows only the nonce'd script). | cards | ADR 0041 d4, consequences; AGENTS.md | sesh doctor `webui-features` |
| P-289 | A person's memories page and card can be reached by no agent. | cards | ADR 0031 d7 |  |
| P-290 | On the memory card an edit keeps the store's limits and its duplicate rule. | cards | ADR 0037 d8 |  |
| P-291 | Live-view input is accepted only from the larger window and only while the person has taken over. | cards | ADR 0014 d4 |  |
| P-292 | While the person controls the browser, the agent's browser calls wait and then fail; closing the window hands control back. | cards | ADR 0014 d4 |  |
| P-293 | Only the gateway starts a run; the runtime schedules nothing and Open WebUI's automations stay pinned off. | runs | ADR 0029 d2; AGENTS.md | schedule_stack |
| P-294 | Background runs go one at a time and never while a chat turn is in progress. | runs | ADR 0029 d2; ADR 0030 d3; ADR 0043 d7; AGENTS.md | schedule_stack, task_stack |
| P-295 | A schedule's request text, trigger and agent never change after approval. | runs | ADR 0029 d1 |  |
| P-296 | Every schedule ends (90 days at most), extendable only by the person or the operator. | runs | ADR 0029 d1 |  |
| P-297 | Only the gateway posts a result, and only into the owner's own chat. | runs | ADR 0029 d3; AGENTS.md |  |
| P-298 | Pausing, extending, quiet hours and the notification limits are set only on the person's page or its card or by the operator; no connector method reads or changes them. | runs | ADR 0029 d5; ADR 0040; AGENTS.md |  |
| P-299 | An unchanged watched page starts no run. | runs | ADR 0029 d6 |  |
| P-300 | A run's limit is its time: the gateway stops waiting at `run_secs` and posts what arrived, marked as cut short. | runs | ADR 0029 consequences |  |
| P-301 | `task.start` works only during the owner's chat turn and is bound to that chat. | runs | ADR 0030 d1; AGENTS.md | task_stack |
| P-302 | Tasks are capped in number, pieces and time, and the person or the operator can cancel one. | runs | ADR 0030 d2 |  |
| P-303 | Only the gateway works a task, in bounded pieces through the scheduler's one background slot. | runs | ADR 0030 d3; AGENTS.md | task_stack |
| P-304 | A change never runs twice within a task: a repeated change call gets its recorded outcome, unless its policy row says it is safe to repeat. | runs | ADR 0030 d5 |  |
| P-305 | The gateway says in its own words that a task started. | runs | ADR 0030 d2; AGENTS.md |  |
| P-306 | A task waits for an approval or for a site login that isn't stored, instead of acting without it. | runs | ADR 0030 d7; AGENTS.md |  |
| P-307 | A declined or expired ask starts no run; only an approved or provided one starts a background run in that chat. | runs | ADR 0043 d19 |  |
| P-308 | A call that shows a card is never refused for where it is made; in a background run the card rides on the posted result or is dropped, and the agent is told which. | runs | ADR 0043 d20 |  |
| P-309 | An informing effect never blocks; an ask makes the work wait until the person answers or the ask expires. | runs | ADR 0043 d11 |  |
| P-310 | A watched page is read through the agent's own browser, so through the egress proxy. | egress | ADR 0029 d6 |  |
| P-311 | The gateway reaches a person's files only as their owner, with that person's key. | files | ADR 0036 d2; AGENTS.md |  |
| P-312 | Each file is read once, on the model channel, by a call that can't act. | files | ADR 0036 d4; AGENTS.md |  |
| P-313 | `files.write` uploads only a plain file (`.txt`, `.md`, `.csv`) into the owner's files, as the owner; the agent never names where it goes. | files | ADR 0036 d10 |  |
| P-314 | A connector that takes a file reference resolves it with the owner check (`connectors::attachment`), never a bare lookup. | files | AGENTS.md; ADR 0036 d8 |  |
| P-315 | A file filed with `docs.upload` or uploaded with `browser.upload` is under those methods' own approval behaviour; bytes go into a page's file field only after the person approves. | files | ADR 0036 d13; ADR 0013 d5 |  |
| P-316 | A made PDF holds Latin, Greek and Cyrillic text only; content in another script is refused, saying so. | files | ADR 0036 d15; AGENTS.md |  |
| P-317 | The operator's file removal deletes from Open WebUI as the owner, then the gateway's entry and index item. | files | ADR 0036 d16 |  |
| P-318 | A file that can't be read is kept as such with the gateway's own reason, and a file not read within the turn's 20 seconds is listed as not read. | files | ADR 0036 d4, d6 |  |
| P-319 | A near-duplicate memory is updated, not added. | index | ADR 0015 d1 |  |
| P-320 | A passage whose recorded embedding model or size differs from the configured one waits to be embedded again and is not compared meanwhile. | index | ADR 0034 d6, consequences |  |
| P-321 | Search degrades and says so: with the embedding or reranking model down or slow it returns phrase and word matches or the fused order, and the reply carries `meaning` and `reranked`. | index | ADR 0034 d7; ADR 0035 consequences | sesh doctor `search` |
| P-322 | Passages holding every quoted phrase come before all others, whatever the reranker says; exact phrases and codes in the fixed question set are all found. | index | ADR 0034 d4, d11; AGENTS.md | the fixed question set in `index/fixture/` (unit tests; `sesh search check`); search_stack |
| P-323 | Embedding and reranking are called only on the gateway's model channel. | model | ADR 0034 d5; AGENTS.md |  |
| P-324 | A text call that can't fit its model's context limit fails as too long before it is sent. | model | ADR 0035 d6; AGENTS.md |  |
| P-325 | A text to embed or score is cut at a character boundary to what the model takes; a question that alone exceeds the limit fails the call. | model | ADR 0035 d6 |  |
| P-326 | Model-channel calls take turns: one at a time by default, and a background purpose waits while a chat turn is in progress. | model | ADR 0033 d6 |  |
| P-327 | A real install's inference configuration is whole or it doesn't start: `sesh up` refuses an incomplete one before it starts, stops or writes anything. | model | ADR 0035 d1, d2; AGENTS.md | sesh doctor `inference-setup` |
| P-328 | `sesh init` writes nothing when the resulting `sesh.toml` would be incomplete. | operator | ADR 0035 d2; AGENTS.md |  |
| P-329 | Commands that don't start the stack (backup, restore, doctor, audit, secret) still load an incomplete `sesh.toml`. | operator | ADR 0035 d3; AGENTS.md |  |
| P-330 | `sesh doctor`'s `model-channel` runs the channel's self-checks with content of sesh's own. | model | ADR 0033 d7; AGENTS.md | sesh doctor `model-channel`; channel_stack |
| P-331 | Clients call model aliases, never engines; no component names an engine and sesh depends only on the OpenAI-compatible API. | model | constitution IX; ADR 0005 |  |
| P-332 | `sesh doctor` checks that each alias answers and that tool calling works. | model | ADR 0005 |  |
| P-333 | The admin CLI and operator skills can be reached by no agent. | operator | constitution, Operator mode |  |
| P-334 | `sesh backup` writes one archive of everything (each service's database, the data volumes, configuration, secrets, the gateway's files) with a manifest of versions and checksums. | operator | ADR 0024 d2; AGENTS.md |  |
| P-335 | `sesh restore` verifies the whole archive before changing anything, and refuses existing data unless `--replace`, which backs it up first. | operator | ADR 0024 d3; AGENTS.md |  |
| P-336 | `sesh up` backs up before any schema step and applies numbered steps in order. | operator | ADR 0024 d4; AGENTS.md |  |
| P-337 | `sesh up` refuses stored data newer than itself and a gateway image older than the stored data; the gateway refuses at start a schema newer than its own. | operator | ADR 0024 d4; AGENTS.md |  |
| P-338 | The database hand-over migration is idempotent and never uses `REASSIGN OWNED`, so it moves nothing outside each service's own database. | operator | ADR 0010 d3 |  |
| P-339 | An extension that needs the superuser is created by the migration, never by a service. | operator | ADR 0010 consequences |  |
| P-340 | `sesh doctor` refuses to run below the pinned minimum versions of security-relevant components. | operator | constitution, Pinned minimum versions |  |
| P-341 | `sesh secret rotate` refuses unless the stack is up, and takes a lock. | operator | ADR 0021 d5 |  |
| P-342 | `sesh doctor` checks that the gateway can sign in to the secret store. | operator | ADR 0021 consequences |  |
| P-343 | A person replacing their own Open WebUI key stops the gateway's posts without losing them: results wait, and `sesh doctor`'s `webui-chat-keys` reports it. | operator | ADR 0029 consequences |  |
| P-344 | An operator's change to another service's admin password goes through that service's one module. | operator | ADR 0021 d6 |  |
| P-345 | Every guarantee has at least one automated check, including a negative test for every isolation rule; a change that weakens or removes a check must update the constitution in the same change. | other | constitution X |  |
| P-346 | No guarantee is dropped by the gateway's reorganisation without the constitution saying so: the change is complete only when every ledger line names its check. | other | ADR 0043 d22; constitution X |  |
| P-347 | A feature is reached by another only through its declared interface, and the core names no feature. | other | ADR 0043 d1, d2 | the principles test's layer check (ADR 0043 consequences) |

## Possibly stale

- **Show methods only in the owner's chat turn.** ADR 0037 d7, ADR 0040 d7, ADR 0039 d10 and AGENTS.md say `memory.show`, `schedule.show` and `browser.logins` work only in the owner's chat turn (P-rows under cards); ADR 0043 d20 says a call that shows a card succeeds wherever it is made.
- **No credential card in a background run.** ADR 0039 d1 (no card in a scheduled run) and AGENTS.md (only for a call refused in the owner's chat turn) against ADR 0043 d11 and d19, where an ask (provide a login) makes any run wait and its answer starts a run.
- **How a late approval outcome reaches the agent.** ADR 0028 d3 and AGENTS.md: as a notice in the agent's next reply. ADR 0043 d19: an approved or provided ask starts a background run in that chat.
- **Credentials never through a chat.** Constitution III says new credentials reach the store through a one-time form, "never through an agent or a chat"; ADR 0030 d7 said a login is never typed in a frame inside Open WebUI. ADR 0039 d2 reverses the second: a login is typed on a card in the chat (the face of the one-time form). The constitution's wording was not amended.
- **Recall before a turn.** ADR 0027 d5 and AGENTS.md: the runtime makes the one call before a turn (`runtime/src/recall.js`). ADR 0043 d6 and consequences: the runtime stops calling memory; the gateway adds what before-a-turn hooks return.
- **Constitution VII and the product description name Google and email/calendar.** ADR 0042 removes them and leaves the constitution unchanged (it permits, doesn't require); ADR 0026 d1 still lists a reply limit for Google.
- **OpenAI-compatible API only.** Constitution IX and ADR 0005 (chat completions and model listing only) against ADR 0033/0034, where the gateway also needs embeddings and a rerank call through the router (ADR 0032 notes the rerank call needs a provider prefix).
- **Search without models.** ADR 0034 d7 (search degrades to phrases and words when no embedding model is set) is narrowed by ADR 0035: such an install no longer starts; degrading covers only a model that is down or slow.
- **The chat key's reach.** ADR 0029 d3 limits the per-person key to `/api/v1/chats`; ADR 0036 d2 and AGENTS.md widen it to the chat and file routes.
- **The relay forwards unchanged.** ADR 0014 d1 (requests forwarded unchanged, reply streamed back) against ADR 0025 d1-2 and ADR 0036 d5 (reply rebuilt from an allowlist; tools and file parts removed from requests).
- **Frames from Open WebUI itself.** ADR 0025 d5 (`frame-src 'self' <approvals origin>`) is replaced by ADR 0037 d1 (no `'self'`).
- **Notification settings set only on the page.** ADR 0029 d5 against ADR 0040 d3 (the page or its card).
- **One module reaches Open WebUI.** ADR 0021 d6 calls the CLI's `webui.rs` its only route to Open WebUI's API; ADR 0029 makes the gateway's `webui_chats.rs` a second module (recorded in the principle VIII map).
- **The agent re-runs an approved call.** ADR 0007 d1 against ADR 0018 d3 (the gateway runs the stored call) and ADR 0028.
- **Who may have a runtime.** ADR 0017 (only Household agents until 012) against ADR 0022 (no Household; every agent is personal and the relay checks the owner).
- **Memory details in ADR 0015.** Its embedding container (d2), Python plugin (d3) and gated Household writes (d4) are gone (ADR 0034, 0027, 0022); only the owner-from-token, near-duplicate and untrusted-presentation rules are listed above.
- **Tool and connector names.** AGENTS.md and ADR 0006 name `search`, `geo` and `task`; ADR 0043 d7 and d14 rename `task` to `goal` and split `search` and `geo` into four features, so `the_registry_serves_exactly_the_shared_connector_names` and the per-connector adversarial tasks will follow new names.
- **Three checks tied to tables ADR 0043 d10 derives away.** `every_change_says_whether_its_reply_confirms_it` (`CONFIRMS`), `no_card_has_a_line` (`LINES`) and the `WORDS`/`APPROVAL_DISPLAY` completeness test guard hand-kept tables that ADR 0043 says become declarations and types.
