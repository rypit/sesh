# Architecture decision records

ADR 0043 is the current shape of the gateway: features and a core. The
earlier ADRs are history and are not edited to match it beyond their
status lines (`Status`, `Amended by`). The constitution
(`.specify/memory/constitution.md`) outranks every ADR.

| ADR | Title | Status | Decides |
|---|---|---|---|
| [0001](0001-household-agent-platform.md) | sesh is a local-first household agent platform | Accepted; amended by 0013, 0015 | what sesh is: agents behind a gateway, an untrusted executor, local inference |
| [0002](0002-languages-by-trust-zone.md) | Languages by trust zone: Rust for the trusted plane | Accepted; amended by 0013, 0027 | trusted-plane code is Rust; untrusted runtimes use what they need |
| [0003](0003-repository-boundaries.md) | One monorepo for code; per-user and household repos kept separate | Accepted | the repository holds code and no household or per-user data |
| [0004](0004-untrusted-executor.md) | The script executor is untrusted; the gateway holds all authority | Accepted; amended by 0044 | the executor is untrusted and every call it makes is checked by the gateway |
| [0005](0005-any-openai-compatible-inference.md) | Inference: any OpenAI-compatible server, behind model aliases | Accepted; amended by 0015 | clients reach any OpenAI-compatible server only by alias, through the router |
| [0006](0006-model-evals.md) | Model evals run in the admin CLI against a separate eval gateway | Accepted; amended by 0043 | `sesh eval` runs against its own short-lived gateway, executor and fakes |
| [0007](0007-approvals-and-credentials.md) | Approvals by fingerprint and retry; credentials by one-time form | Accepted; amended by 0016, 0018 | approvals are matched by fingerprint, and credentials go into Infisical by one-time form |
| [0008](0008-owners-google-paperless.md) | Agents have owners; the gateway calls Google and Paperless itself | Accepted; amended by 0042 | every agent has an owner, from whom the gateway derives every scope; Paperless is reached by the gateway |
| [0009](0009-rss-feeds.md) | Feeds through Miniflux, an adopted feed service behind the gateway | Accepted; amended by 0043 | feeds go through Miniflux behind the gateway, and an agent may only ask to add one |
| [0010](0010-service-isolation.md) | A database login and a cache per adopted service | Accepted | each service has its own Postgres login and its own Redis |
| [0011](0011-network-isolation.md) | No shared network; each database login bound to its own network | Accepted | no catch-all network; each service is on exactly its listed networks |
| [0012](0012-agent-runtime.md) | An agent runtime reaching only the gateway | Superseded by 0027 | an adopted agent runtime per agent, with only the gateway's tools |
| [0013](0013-browser.md) | The browser: a container per agent, driven by the gateway, online only through the gateway | Accepted | a hardened browser container per agent, driven over CDP, online only through the gateway's proxy |
| [0014](0014-chat-relay-live-view.md) | The gateway in the chat path, for a live browser view inside Open WebUI | Accepted; amended by 0043 | Open WebUI reaches runtimes only through the gateway's chat relay, which adds the live browser view |
| [0015](0015-memory.md) | Memory in the gateway's database, embeddings from a local CPU service | Accepted; amended by 0027, 0031, 0043 | memories are a table in the gateway's database, recalled as untrusted data |
| [0016](0016-private-audit-and-notifications.md) | The audit log and push notifications carry no personal content | Accepted | audit summaries and notifications carry no personal content |
| [0017](0017-executor-port-runtimes-database.md) | The executor port binds per network; personal runtimes wait for an owner check; one module reaches Postgres | Accepted; amended by 0043, 0044 | where the executor port binds, and one module reaches Postgres |
| [0018](0018-approvals-run-the-stored-call.md) | Approvals show the stored call in full, and the gateway runs it on approval | Accepted | the approval shows the stored call, and the gateway runs it once on approval |
| [0019](0019-one-connector-shape.md) | Every connector has one shape, and the gateway reaches it only through that shape | Superseded by 0043 | one `Connector` trait and registry, reached only through the trait |
| [0020](0020-audit-before-effect.md) | A call that changes something is audited before it acts, and again after | Accepted; amended by 0043 | a change is audited before it acts and again after |
| [0021](0021-secret-rotation.md) | Secrets are classed, never silently regenerated, and rotated one at a time | Accepted | every secret is classed in `SECRETS`, never silently regenerated, rotated one at a time |
| [0022](0022-personal-agents-only.md) | Every agent is one person's; the chat relay checks the owner; there is no Household | Accepted; amended by 0031 | every agent is one person's, and the relay forwards a chat only from its owner |
| [0023](0023-standing-rules.md) | Connectors declare their policy; a person's standing rules decide calls that would ask | Accepted; amended by 0043 | each change has a declared policy, and a person's standing rules decide calls that would ask |
| [0024](0024-admin-listener-and-backups.md) | The admin API on its own loopback listener; backups, restore and schema versions | Accepted; amended by 0043 | the admin API is on a loopback listener; backup, restore and schema versions |
| [0025](0025-open-webui-hardening.md) | Open WebUI gets plain replies, and its own ways out are pinned off | Accepted | the relay forwards plain replies only, and Open WebUI's ways out are pinned off |
| [0026](0026-hardening.md) | Hardening: reply limits, the feed check, the audit reader, retention, alerts, the login limit and two principle checks | Accepted | reply limits, the feed check, the operator's audit reader, retention, alerts and principle checks |
| [0027](0027-agents-sdk-runtime.md) | The agent runtime is the Agents SDK in workerd, holding no credential | Accepted; amended by 0031, 0043 | the runtime is the Agents SDK in workerd, in three workers, with no credential in the agent's code |
| [0028](0028-approvals-that-wait.md) | A gated call's reply waits for the person, and later outcomes come unasked | Accepted; amended by 0043 | a gated call's reply waits for the person, and later outcomes arrive as notices |
| [0029](0029-schedules.md) | The gateway owns schedules, starts their runs, and posts results into the person's chat | Accepted; amended by 0043 | only the gateway starts scheduled runs and posts their results into the owner's chat |
| [0030](0030-long-tasks.md) | The gateway owns long tasks; an agent starts one without asking | Accepted; amended by 0043 | the gateway works long errands in pieces, recording each step; starting one asks nobody |
| [0031](0031-identity-and-profile.md) | The gateway tells each agent who it is; a profile of the person reaches every turn as untrusted notes | Accepted; amended by 0043 | the identity block for every turn, and a bounded profile as untrusted notes |
| [0032](0032-inference-stack.md) | Tests get an inference stack of their own, which never ships | Accepted | a test-only llama.cpp stack with tiny pinned models |
| [0033](0033-model-channel.md) | The gateway reaches models through one channel that can't act | Accepted | the gateway's one model channel: fixed purposes, no tools, untrusted replies |
| [0034](0034-search.md) | One index and one search for everything a person has, with models from the inference layer | Accepted; amended by 0043 | one owner-scoped index searched by phrase, words and meaning |
| [0035](0035-inference-setup.md) | The whole inference configuration is required at setup, with a context limit per model | Accepted | a real install needs every alias, the vector size and a context limit per model |
| [0036](0036-files.md) | A person's files stay in Open WebUI; the gateway reads them as their owner and tells agents what is in them | Accepted; amended by 0043 | files stay in Open WebUI, read by the gateway as their owner; no file's bytes reach a runtime |
| [0037](0037-frames-in-the-chat.md) | The chat shows only sesh's frames, and only the chat shows them; a person's memories are a card there | Accepted; amended by 0041, 0043 | only the gateway's frames show in the chat, only Open WebUI may frame them; the memory card |
| [0038](0038-approval-summaries.md) | An approval is a question and a summary in the gateway's words, with the whole call one tap away | Accepted; amended by 0043 | an approval is a fixed question and a summary, with the whole call one tap away |
| [0039](0039-credential-cards.md) | A missing secret is asked for on a card in the chat, and a login is typed in it | Accepted; amended by 0041, 0042, 0043 | only the gateway puts up a card for a missing secret, and a login is typed in it |
| [0040](0040-cards-in-place-of-links.md) | Every frame in the chat is a card; a person's schedules and tasks are a card there | Accepted; amended by 0041, 0043 | every frame is a card, and a person's schedules and tasks are one |
| [0041](0041-cards-from-one-model.md) | Cards from one model, on Open WebUI's theme, and what they show the agent is the agent's too | Accepted; amended by 0042, 0043 | every card is built from one closed model, on Open WebUI's theme, and the agent gets its summary |
| [0042](0042-google-removed.md) | Google is removed for now | Accepted; amended by 0043, 0045, 0046 | the `mail`, `calendar` and `contacts` connectors are removed, and nothing reaches Google |
| [0043](0043-features-and-a-core.md) | The gateway is features and a core | Accepted; amended by 0044, 0045, 0048 | the gateway is a core and features, with one kernel running every action from every surface |
| [0044](0044-direct-tools-scripts-by-grant.md) | An agent's tools are MCP tools; scripts are a grant | Accepted; amended by 0045, 0048 | each action is an MCP tool an agent calls directly; scripts and their executor exist only for an agent the operator grants them |
| [0045](0045-google-returns-through-its-mcp-servers.md) | Google returns, through its hosted MCP servers | Accepted; amended by 0046, 0047 | the gateway alone reaches Google's hosted MCP servers, for `google_calendar`, `google_mail` and `google_docs`, each with its own grant; a feature's id may hold underscores |
| [0046](0046-contacts-return-through-the-people-api.md) | Contacts return, through the People API | Accepted | `google_contacts` reaches Google's People REST API, the one exception to "only its MCP servers", until Google's server can write; the core carries the token (`cx.rest`) |
| [0047](0047-sheets-and-slides-through-their-mcp-servers.md) | Sheets and Slides, through their own MCP servers | Accepted | `google_sheets` and `google_slides` reach Google's MCP servers for Sheets and Slides, each with its own grant; every change is asked, and an agent never writes a batch-update request |
| [0048](0048-a-listed-schema-without-text-and-list-bounds.md) | An agent is listed a schema without text and list bounds | Accepted | an agent's tool list leaves out a text's and a list's bounds; the kernel checks the full schema, and a refusal names the bound |
