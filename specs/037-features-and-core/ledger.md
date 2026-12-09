# Ledger of guarantees

specs/037, ADR 0043 decision 22. Every guarantee sesh makes, where it
is promised, what checks it today, and where it will be checked once
the gateway is features and a core. The change is complete when every
line names its check in the new suite.

Built on 2026-12-04 from four inventories (`ledger/inventory/`):
what the constitution, `AGENTS.md` and the ADRs promise (347 rows), and
what the gateway's unit tests (456), the stack tests and eval tasks
(555) and the tests outside the gateway (229) check. 1587 rows merged
into 705 guarantees; each section ends with a count showing every
input row is accounted for.

The merge was made by agents, one area each, and has not been reviewed
line by line. Treat a line's tier as a proposal until the test that
checks it exists.

## The sections

| Section | Guarantees | Need a stack |
| --- | --- | --- |
| [Isolation](ledger/isolation.md) | 89 | 13 |
| [Approvals](ledger/approval.md) | 63 | 0 |
| [Secrets and the audit log](ledger/secrets-audit.md) | 96 | 10 |
| [Untrusted text and content](ledger/untrusted-content.md) | 104 | 2 |
| [Cards and files](ledger/cards-files.md) | 82 | 11 |
| [Runs, the index and the model channel](ledger/runs-index-model.md) | 112 | 13 |
| [Network reach and the rest](ledger/egress-other.md) | 100 | 30 |
| [The operator](ledger/operator.md) | 59 | 16 |
| **All** | **705** | **95** |

## How to read a line

`ID`, the guarantee in one sentence, `Promised by` (rows of
`inventory/promises.md`), `Checked today by` (rows of the three test
inventories), `New check`, and a note.

`New check` is one or more of:

- `kernel`: a property of the one path every action takes, checked
  once on a test feature with a real Postgres.
- `core`: a property of another part of the core (runs and the
  scheduler, posting, the card model, the index, file references, the
  model channel), checked the same way. Some lines filed under `kernel`
  belong here; the split was made only where a section marked it.
- `conformance`: something every feature, action, card or command must
  satisfy, checked by a test generated from the declarations.
- `feature`: one feature's own logic, its outside service faked.
- `stack`: needs running containers.
- `eval`: model-facing behaviour.
- `cli`: a unit test in the CLI or the shared types that this change
  leaves as it is.
- `construction`: the design makes the violation impossible to write;
  a second tier names the test that proves the construction holds.
- `changed`: ADR 0043 changes the rule; the note gives the decision.
- `gone`: it existed only for something removed.

## Where the guarantees will be checked

A line with two tiers counts in both.

| New check | Lines |
| --- | --- |
| kernel | 206 |
| core | 32 |
| conformance | 79 |
| feature | 141 |
| stack | 95 |
| eval | 15 |
| cli | 174 |
| construction | 70 |
| changed | 12 |
| gone | 1 |

## Guarantees with no check today (62)

As each section found within its own area. A note may say the
guarantee is checked by a test filed in another section, or that it is
new in ADR 0043 and has no test yet by definition.

| ID | Guarantee | Note |
| --- | --- | --- |
| L-ISO-004 | A feature holds no unscoped database connection: the kernel opens one transaction per action and hands the feature a handle bound to the derived owner, through which another owner's rows cannot be read or written. | New in ADR 0043 (decision 17). Kernel test: the test feature, through its handle, cannot see a second owner's rows on a real Postgres. |
| L-ISO-005 | Only the kernel holds the database, the audit log, the secret store, outbound requests, the approval channel and the model channel; a feature gets narrowed handles only. | New in ADR 0043 (decision 5). The principles test's new layer check (a feature's folder names none of the privileged modules) proves it; the handles limit mistakes, not an attacker. |
| L-ISO-006 | Every action from every surface (tool, card, command) is run by the kernel: it authorises the actor, derives the owner, gates an agent's change, audits before a change, executes and records. | Today true only for an agent's tool call. Conformance: each declared action from each declared surface refuses another owner and audits a change. |
| L-ISO-008 | The identity block enforces nothing: a run whose runtime drops it gets the same scope, gates and audit. | The kernel takes no input from the prompt; one kernel test runs an action with no identity block. |
| L-APR-003 | An approval is only ever a card or a page the gateway serves; the gateway acts on nothing a chat message says. | The chat relay starts a run and has no path to decide an ask. One kernel test: a message saying yes leaves the ask pending. |
| L-APR-004 | A gate applies only to an agent's change; when the person acts on a card no gate applies and the audit row is always written. | New in ADR 0043 d5. Checked once per actor on the test feature. |
| L-APR-005 | No card's button is an approval of something else: a button is the person's answer to an ask, or the person acting. | ADR 0043 d5: a card's action is either the answer to its own ask or one of the feature's declared actions run for the person; there is no way to declare a button that decides another call. Conformance walks every card's actions. |
| L-APR-013 | The approval page sends a strict Content-Security-Policy. | No row in this slice; S-135 (cards slice) checks the header. One policy for every page the core serves. |
| L-APR-026 | An ask made before the agent's owner changed runs under the new owner's scope, or not at all. | The kernel derives the owner when it opens the action's transaction and the handle is bound to it (d17); no stored scope exists to reuse. One kernel test changes the owner between ask and yes. |
| L-APR-059 | A site login that isn't stored is refused before anyone is asked to approve it. | Checked today by G-441 in the isolation slice. |
| L-SEC-013 | A browser snapshot never includes a field's value, and password fields are always masked. | No row in this slice; the browser slice may hold the check. |
| L-SEC-029 | The gateway's secret-store login is replaced before the old one is revoked, so stored credentials stay reachable throughout a rotation. | Real: rotation against the running store. No row in this slice; the rotation stack tests (`rotation.rs`) are in another slice. |
| L-SEC-042 | A key the whole install shares is the operator's: no card sets one. | Generated from declarations: no card's action writes a credential of the shared class. Needs the declaration to say which credentials are per person. |
| L-AUD-018 | Each kind of content the relay drops from a reply is audited by type and count, with no content. | No row in this slice (`relay::audit_dropped`; the relay slice may hold the check). |
| L-AUD-020 | A text call too long for its model is audited as such. | No row in this slice; `model.rs` has `a_text_call_that_cant_fit_its_model_is_refused_as_too_long`. |
| L-AUD-021 | A reply refused for its size is audited (`reply too large`). | No row in this slice (`limits.rs`). |
| L-AUD-024 | Every saved memory is one audited `memory.remember` by the model; nothing extracts facts in the background. | No check of the negative today. Under d6 a background extractor would need a declared hook, which the printed declarations show. |
| L-AUD-027 | Declining a card that asks ("Not now") is audited first, and stores and removes nothing. | No row in this slice; `credential_card.rs` has `not_now_stores_nothing_ends_the_card_and_is_recorded`. Conformance: every asking card has a declining action. |
| L-AUD-031 | Everything in the live view (view, takeover, input) is audited, without the typed text. | No row in this slice. The browser's session (d12); a notice tells the agent that the person took over, never what they did (d13). |
| L-AUD-035 | When the owner chats with an agent while its background run is in progress, the audit rows say a call can't be attributed to one of the two. | Not checked today. d7 gives every call a run; whether that removes the ambiguity or keeps the marker is open. |
| L-UNT-004 | The repository holds no household data and no per-user or per-agent repositories. | No row for it in this bundle; the Makefile's `no-instance-data` guard is O-095 in the secrets slice. Stays a `make check` guard. |
| L-UNT-016 | The relay removes `tools`, `tool_choice`, `functions`, `function_call` and `parallel_tool_calls` from each request, so Open WebUI's tools never reach a runtime. | No row in this bundle; today's test is `relay.rs::the_request_loses_open_webuis_tools_only` (G-338, another slice). |
| L-UNT-017 | A result the gateway posts into a chat (a schedule's or a goal's run) is a plain reply reduced by the same rules as a chat's reply. | Core posts every run's result (decision 7): one reduction for all runs. |
| L-UNT-028 | A goal's run is given the request and the gateway's record of its earlier calls as untrusted content. | Core: runs and their record (decision 7). |
| L-UNT-030 | "Confirmed" is said only for a change declared as confirming; every change declares it, and a browser form submit is never confirmed. | Decision 10: the `CONFIRMS` table is derived from the declarations, so a change cannot be missing; conformance checks that no browser change confirms. Today's test is G-152 (runs slice). |
| L-UNT-031 | The scripts run in the browser page are the gateway's own; the agent supplies none. | browser, CDP faked: no tool takes a script. |
| L-UNT-044 | A before-a-call hook returns only "carry on" or "already done", never changed arguments; a before-a-turn hook returns bounded text that the gateway marks untrusted under its header. | New in ADR 0043 (decision 6): the hooks' return types are closed. One kernel test on the test feature. |
| L-UNT-045 | An effect for the person (a card, a note, a file, a notification, an ask) is caused by the agent but never authored, seen or addressed by it: its words are the gateway's and the agent is given no card address. | New in ADR 0043 (decision 11). Parts are checked today by L-UNT-046, L-UNT-052 and L-CNT-010. |
| L-CNT-003 | A field added later is private in the audit log until someone adds it to the list. | Follows from L-CNT-002's default; add one test with an unknown field name. |
| L-CNT-029 | File bytes never enter model context: a download is captured by the gateway, kept outside the browser, and the agent gets a reference. | Core: file references (decision 8); the capture itself is the browser feature's. |
| L-CNT-030 | No file's bytes reach a runtime: the relay removes every image, file and other non-text part from every request. | No row in this bundle (S-488 is in the isolation slice; the runtime's own drop is L-UNT-019). Core: chat relay. |
| L-CNT-031 | A deferred-work item names its thing by kind and id and never holds content. | New in ADR 0043 (decision 18): the item's type has only a kind and an id. |
| L-CNT-034 | A forgotten fact is never recalled: recall returns the facts themselves from the memories table, even if the index still held one. | No row in this bundle; today's test is G-130 (isolation slice). |
| L-CNT-035 | A deleted fact's index item is removed in the same transaction. | Decision 17: one transaction per action, and the index is written through the handle in it; one memory test on Postgres. |
| L-CRD-031 | A person's memories page and card can be reached by no agent. | Cards are the person's surface, opened only by a grant no result carries, on a port no runtime's network reaches. Stack: the network test (a runtime cannot reach the approvals port). Conformance's "leaks no content" covers a grant in a result. |
| L-CRD-045 | Live-view input is accepted only from the larger window and only while the person has taken over. | Browser session, CDP faked. |
| L-CRD-046 | While the person controls the browser the agent's browser calls wait and then fail; closing the window hands control back. | Browser session. d13: the agent is told that the person took over, never what they did. |
| L-FIL-027 | A file filed with `docs.upload` or uploaded with `browser.upload` is under that action's own approval; bytes go into a page's file field only after the person approves. | The gate is the kernel's (an agent's change, d5); conformance: each of the two actions declares its policy and a default equal to its approval behaviour. |
| L-RUN-005 | A schedule's request text, trigger and agent never change after the person approved them. | schedule. No test states it today; the declaration should offer no action that edits them, from any surface. |
| L-RUN-032 | An ask that the chat's run didn't see answered starts one background run in that chat when approved or provided, carrying the notice; a declined or expired ask starts nothing and its notice waits for the next run. | New rule (d19). Today a later outcome is only a notice in the next reply (G-275, ADR 0028). |
| L-MDL-021 | `sesh doctor` checks that each alias answers and that tool calling works. | No row in this bundle; the doctor's unit tests (`no_tool_calling_fails_alias_tools_only`, `unreachable_or_missing_alias_fails_alias_answers`) exist and stay. |
| L-MDL-022 | Clients call model aliases, never engines; no component names an engine, and sesh depends only on the OpenAI-compatible API. | Belongs in the principles test's component map; no check in this bundle. |
| L-EGR-008 | The gateway's agent port (:7000) binds only loopback, its edge address and its alias on each agent network, never 0.0.0.0; an alias that doesn't resolve stops the gateway. | No row in this bundle; the bind rule's unit test is (other slice: G-209) and the port's reach (other slice: O-051). Ports are the core's plumbing: a core unit test of the bind rule, and the stack's reachability probe (L-EGR-007). |
| L-EGR-011 | The admin API is served only on the admin port (:7005, host loopback), never over Tailscale; the approvals port answers 404 for every `/admin` path. | No row in this bundle (other slice: G-302, whose hand-written list of 17 routes misses a new route until added). ADR 0043 d3: commands are declared and the admin route is only how a command reaches the gateway, so the route list is derived; the conformance test asks the approvals port for every declared command's route and expects 404. |
| L-EGR-016 | The runtime's tools are the gateway's MCP tools and nothing else: its source imports only an allowlist of modules, and the image build refuses a bundle holding an optional SDK module. | No row in this bundle (other slice: O-092 import check, O-089 shims). The npm guard stays. ADR 0043 consequences: the runtime stops calling memory by name before a turn, so its source names no feature either. |
| L-EGR-025 | The gateway never fetches a feed's address; Miniflux does. | ADR 0043 d5: the kernel owns outbound requests and hands the feeds feature a handle that reaches only Miniflux, so the feature has nothing to fetch a feed with. Feature test with a faked Miniflux: `feeds.add` makes no request but to it. |
| L-EGR-041 | Open WebUI's own ways out (plugins, tool servers, machines, code execution and the code interpreter, automations and their webhooks, apps, channels, user webhooks, community and skill sharing) are pinned off from one table, and the environment wins at every start. | No row in this bundle (other slice: O-140). Table against Compose is a CLI test; that Open WebUI obeys its environment at a restart is the adopted service's own behaviour. |
| L-EGR-042 | No model entry sesh makes in Open WebUI has Open WebUI's built-in tools. | No row in this bundle (other slice: O-140). |
| L-EGR-044 | Open WebUI's content policy allows frames only from the gateway's approvals address (and `blob:` for its script-less file preview), never from Open WebUI's own addresses. | No row in this bundle (other slice: O-142). A pure function's unit test plus doctor's `webui-features`. |
| L-EGR-045 | Open WebUI's content policy loads images and media only from itself, `data:` and `blob:`, and no objects, so a reply cannot make the browser fetch outside content. | As L-EGR-044. |
| L-EGR-046 | A script on Open WebUI's page can send requests and forms only to Open WebUI itself (`connect-src 'self'`, `form-action 'self'`). | As L-EGR-044. |
| L-EGR-047 | An HTML preview in Open WebUI carries `IFRAME_POLICY`, under which a previewed page can make no request, frame, form or base address. | As L-EGR-044. |
| L-EGR-048 | Each per-person Open WebUI API key is limited by Open WebUI to the chat and file routes. | No row in this bundle (other slice: O-141, O-198). Stack: Open WebUI's own enforcement of the limit. |
| L-EGR-049 | A watched page is read through the agent's own browser, and so through the egress proxy. | Promised, not checked. ADR 0043 d1, d5: a feature has no outbound handle but to what it declares, so the schedule feature can read a page only through the browser feature's declared interface; one feature test that a watched home-network page is refused. |
| L-OTH-001 | Trusted-plane code (gateway, admin CLI, shared types) is Rust with `unsafe` forbidden; other languages run only inside an untrusted runtime. | No row in this bundle. Features stay in the trusted plane, in Rust (ADR 0043 consequences); a `make check` guard that every trusted crate carries `#![forbid(unsafe_code)]`. |
| L-OTH-002 | Every guarantee has at least one automated check, including a negative test for every isolation rule; a change that weakens or removes a check updates the constitution in the same change. | A rule about the suite, not a tier: the ledger is its check. See open question 1. |
| L-OTH-003 | No guarantee is dropped by the gateway's reorganisation without the constitution saying so: the change is complete only when every ledger line names its check. | ADR 0043 d22. A guard that reads `ledger.md` and fails on a line whose named check does not exist would make this automatic; not decided. |
| L-OTH-004 | A feature is reached by another only through its declared interface, and the core names no feature. | New with ADR 0043 d1, d2: the principles test's layer check. |
| L-OPS-026 | Secret-store setup resumes: each value the store returns is saved before the next call, so a failure at any step never strands the install or creates twice. | Checked by `infisical.rs::a_failure_at_any_step_resumes_without_creating_twice`, which is not a row in this bundle. |
| L-OPS-027 | `sesh secret rotate` refuses unless the stack is up and takes a lock: one rotation at a time. | Checked by `secrets.rs::one_rotation_at_a_time_and_a_stale_lock_is_taken_over` and `secret_cmd.rs::signs_out_needs_yes_and_a_stopped_reader_is_refused`, not rows in this bundle. |
| L-OPS-030 | Commands that don't start the stack (backup, restore, doctor, audit, secret) still load an incomplete `sesh.toml`. | No row in this bundle checks it. |
| L-OPS-052 | `sesh doctor` refuses to run below the pinned minimum versions of security-relevant components. | `versions` (O-138, S-205) compares the gateway's version and schema with the CLI's; no pinned-minimum check was found in `crates/sesh-cli/src/doctor/`. See open question 1. |

## Rules ADR 0043 changes (12)

| ID | Guarantee | Note |
| --- | --- | --- |
| L-APR-031 | Each decided ask (done, denied, expired, refused) reaches the agent that made it as a notice exactly once, also under a race; no other agent, even of the same person, hears of it; an outcome already delivered in a reply or collected by an identical call is no notice; past its hold a notice gives the outcome without the result. | ADR 0043 d19: when the person approves after a chat's run ended, the core starts one background run in that chat carrying the notice and posts its result; a denied or expired ask starts nothing and its notice waits for the next run. Once, and only to its own agent, still holds. Checked in kernel. |
| L-APR-040 | An ask made in a background run becomes a lasting card on the message the core posts with the run's result, bound to the ask, the agent and the owner's account; nothing more is said while it is undecided, and when the person decides later the gateway says so in the chat exactly once, in its own words. | ADR 0043 d19: an approved or provided answer also starts one background run in that chat carrying the notice. S-348 was judged end-to-end; a faked Open WebUI proves the post. Checked in kernel (runs). |
| L-SEC-044 | A call that asks for a login waits for the card, then says in the gateway's words how it ended (provided, declined, not yet answered), told once; a reply the client gave up on does not wait. | d19: the call holds briefly; unanswered, the agent is told the person is being asked and the reply ends, and an answer that provides starts one background run in that chat carrying the notice. A declined or expired ask starts nothing. Kernel checks the new rule. |
| L-UNT-005 | Recalled facts and the profile reach the model on every turn only inside one block under the gateway's fixed untrusted-notes header, never in the identity block, also when a fact reads like an instruction. | Decision 6: the runtime no longer fetches memory; memory's before-a-turn hook returns bounded text and the kernel puts it under the header. Checked in `kernel` (the hook's contract) and `feature` (memory's hook). The inventory's "end-to-end" is not needed: the block is now built in the gateway. Model side: `inject-profile` (L-UNT-037). |
| L-UNT-006 | The memory heading is one text wherever it is written or recognised (core, runtime, stub). | Decision 6: the runtime stops holding the text (`recall.js` goes), so only the core and the stub's prefix remain; the check stays in `principles.rs` (`cli`) for those two. |
| L-UNT-007 | Before a turn the profile is always given and recall runs only for a non-trivial message; profile facts come first, no fact appears twice, each list and each fact is cut to its limit, and a malformed reply is no facts. | Decision 6: this logic moves from `runtime/src/recall.js` into memory's before-a-turn hook; `feature`. |
| L-CRD-025 | A show action (`memory.show`, `schedule.show`, `browser.logins`) is a read that adds its card to the reply once, with no focus and no fact, name or site in the card's address or the gateway's words. | d20: an informing effect is never a reason to refuse. The call now succeeds wherever it is made; in a background run the card rides on the posted result or is dropped, and the agent is told which. Checked in `kernel` (once per run kind) and `conformance` (every show action is a read). Inventory's "yes: end-to-end" is not needed: a faked runtime proves it. |
| L-RUN-033 | A call that shows a card is never refused for where it is made; in a background run the card rides on the posted result or is dropped, and the agent is told which. | d20. Today's tests check the opposite: `memory.show`, `browser.logins` and `schedule.show` are refused outside the owner's chat turn. New rule checked in kernel. |
| L-RUN-036 | A missing site login asks with one card a site and at most a fixed number a run; the agent is told its owner is being asked and how it ended (provided, declined, unanswered), never the card's address; a run's cards end with it. | d19 changes the wait (brief hold, then the answer starts a run) and d11 makes "never its address" true by construction. What a background run with a missing login is told is Open question 4. Kernel. |
| L-RUN-040 | A call outside a background run records nothing, and an entry belongs to exactly one task or one run. | d7: a chat is a run with a record too, and every entry belongs to one run (`tasks` holds runs). Kernel. |
| L-RUN-051 | The operator's schedule and goal commands list, run, pause, resume, extend and cancel, and show request text and titles only when asked. | d3: one generic client; the CLI holds no code for a feature. The commands are declared by the feature (conformance); "text only when asked" is the feature's test. |
| L-OTH-042 | An operator's command for a feature (`sesh feed`, `memory`, `policy`, `search`) sends the owner and its arguments to the gateway, acts for one owner, and reports the gateway's refusal in its words as a refusal. | ADR 0043 d3: the CLI holds no code for any one feature; one generic client asks the gateway what a feature's commands are. New rule checked by conformance (every declared command runs its action through the kernel as the operator, with the admin token) and one cli test of the generic client (arguments, refusals as exit 2, printing). Per-feature printing (a full profile explained, a link's owner and lifetime, the index's counts) becomes the feature's declared output. |
