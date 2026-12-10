# Ledger: loose ends

Part of the ledger of guarantees (specs/037, ADR 0043 decision 22). See
`../ledger.md` for how to read a line.

Written on 2026-12-04 from `../ledger.md`, the eight section files,
ADR 0043 (26 decisions), `../vocabulary.md`, `../contracts/core.md`,
`../tasks.md`, the constitution (2.2.0) and the code as it is today.
`dN` is a decision of ADR 0043; `§N` is a section of the contract.
Question sources are written `ISO 3` (isolation, question 3), `APR`
(approvals), `SEC` (secrets and audit), `UNT` (untrusted and content),
`CRD` (cards and files), `RUN` (runs, index, model), `EGR` (network
and the rest), `OPS` (the operator).

What was opened in the repository to decide a line is named in its
note. Nothing was run: a test is called a check here because it exists
and asserts the thing, not because it was seen passing.

## 1. Real gaps

`ledger.md` lists 62 guarantees with no check today. 18 are real gaps:
the documents promise them today and no test checks them.

| ID | Guarantee | Promised by | Tier that should check it | Note |
|---|---|---|---|---|
| L-ISO-008 | The identity block enforces nothing: a run whose runtime drops it gets the same scope, gates and audit. | ADR 0031 d3 | kernel | One test: an action with no identity block. |
| L-APR-003 | An approval is only ever a card or a page the gateway serves; nothing a chat message says decides one. | ADR 0029 consequences | kernel | A message saying yes leaves the ask pending. |
| L-APR-026 | An ask made before the agent's owner changed runs under the new owner's scope, or not at all. | ADR 0018 consequences | kernel | L-APR-025 re-checks the agent and the feature, never an owner change. |
| L-SEC-029 | The gateway's secret-store login is replaced before the old one is revoked. | ADR 0021 d5 | cli (the order of calls, the store faked); stack keeps the result | L-OPS-022 (S-113) checks only that a stored credential reads back after the rotation. No test in `secret_cmd.rs` or `infisical.rs` asserts the order. |
| L-SEC-042 | A key the whole install shares is the operator's: no card sets one. | ADR 0039 d7; AGENTS.md | conformance | Needs the declaration to say which credentials are per person (question 22). |
| L-AUD-024 | Every saved memory is one audited `memory.remember` by the model; nothing extracts facts in the background. | ADR 0031 d4 | feature (memory declares no hook or deferred kind that writes a fact) | The negative has no check. |
| L-AUD-031 | Everything in the live view (view, takeover, input) is audited, without the typed text. | ADR 0014 d4 | feature | `browser/live.rs` writes `live.view`, `live.control`, `live.take_over` and `live.hand_back` rows; no test reads them, and no row is written for input. |
| L-AUD-035 | When the owner chats with an agent while its background run is in progress, the audit rows say the call can't be attributed to one of the two. | ADR 0029 consequences | kernel | The code has the rule (`calls.rs`, near line 246) and no test. See question 19. |
| L-CNT-003 | A field added later is private in the audit log until someone adds it to the list. | ADR 0016 | kernel | `redact.rs` hides by default, but its tests use known field names only. One test with an unknown name. |
| L-CRD-045 | Live-view input is accepted only from the larger window and only while the person has taken over. | ADR 0014 d4 | feature | The code has both conditions; no test sends input from the small window or before taking over. |
| L-RUN-005 | A schedule's request text, trigger and agent never change after the person approved them. | ADR 0029 d1 | feature + conformance (no action of any surface edits them) | |
| L-MDL-022 | Clients call model aliases, never engines; no component names an engine. | constitution IX; ADR 0005 | cli (the principles test) | L-MDL-001 checks the router's half (a raw model name is refused). Nothing checks that sesh's code names no engine. |
| L-EGR-025 | The gateway never fetches a feed's address; Miniflux does. | ADR 0009 d1 | feature | With §4's `outside` handle the feature has only Miniflux's host; one test that `feeds.add` requests nothing else. |
| L-EGR-049 | A watched page is read through the agent's own browser, and so through the egress proxy. | ADR 0029 d6 | feature (a watched home-network page is refused at the read) | `schedule/watch.rs` does read through `browser::call`, but every unit test uses its fixed reader. L-RUN-020's stack step reads a real page without asserting the path. |
| L-OTH-001 | Trusted-plane code is Rust with `unsafe` forbidden; other languages only inside an untrusted runtime. | constitution, Languages; ADR 0002 | cli (a `make check` guard) | Half holds by construction: the workspace lint `unsafe_code = "forbid"`, which all five crates inherit. Nothing fails if a new crate does not inherit it, and nothing checks the languages half. |
| L-OTH-002 | Every guarantee has at least one automated check, including a negative test for every isolation rule. | constitution X | cli (a guard that reads the ledger) | See question 34. |
| L-OPS-030 | Commands that don't start the stack still load an incomplete `sesh.toml`. | ADR 0035 d3; AGENTS.md | cli | `config.rs` tests `missing_inference` on such a file; no test runs one of the commands on it. |
| L-OPS-052 | `sesh doctor` refuses to run below the pinned minimum versions of security-relevant components. | constitution, Pinned minimum versions | cli | No list of minimums and no such check exists anywhere in `crates/`. See question 2. |

**Covered elsewhere (33):** L-APR-013 (by L-CRD-007), L-APR-059
(L-ISO-051), L-SEC-013 (L-OTH-017), L-AUD-018 (L-ISO-033), L-AUD-020
(L-MDL-012), L-AUD-021 (L-EGR-051), L-AUD-027 (L-CRD-041), L-UNT-004
(L-SEC-009), L-UNT-016 (L-ISO-033), L-UNT-017 (L-RUN-010), L-UNT-028
(L-RUN-026), L-UNT-030 (L-RUN-028), L-UNT-031 (L-ISO-049), L-CNT-029
(L-FIL-025), L-CNT-030 (L-FIL-003), L-CNT-034 (L-ISO-058), L-CNT-035
(L-IDX-014), L-CRD-031 (L-ISO-055), L-CRD-046 (L-RUN-056 and
L-CNT-033), L-FIL-027 (L-APR-058 and L-APR-052), L-MDL-021
(L-OPS-046), L-EGR-008 (L-ISO-019), L-EGR-011 (L-ISO-018), L-EGR-016
(L-ISO-035), L-EGR-041 and L-EGR-042 (L-ISO-086), L-EGR-044 to
L-EGR-047 (L-CRD-019), L-EGR-048 (L-ISO-030 and L-ISO-031), L-OPS-026
(L-SEC-030), L-OPS-027 (L-SEC-031 and L-SEC-028).

**New in ADR 0043 (11):** L-ISO-004 (d17, d24), L-ISO-005 (d5),
L-ISO-006 (d4, d5), L-APR-004 (d5), L-APR-005 (d5: ADR 0042 d3 only
records that no such button is left), L-UNT-044 (d6), L-UNT-045 (d11),
L-CNT-031 (d18), L-RUN-032 (d19), L-OTH-003 (d22), L-OTH-004 (d1, d2).

Four of the covering checks are thinner than the line they cover:

- L-SEC-013: L-OTH-017's check (G-456) runs only when
  `SESH_TEST_CHROME` is set (question 28).
- L-UNT-004: L-SEC-009's guard looks for three file names, not for
  household data or a repository.
- L-UNT-017: L-RUN-010's tests show a runtime's embed dropped from a
  post, not the whole reduction.
- L-CNT-035: L-IDX-014 shows the index item gone, by a database
  trigger; "the same transaction" is d17's to prove (question 31).

## 2. Duplicates across sections

Lines in different sections that state the same guarantee. "Keep" is
the line to keep; the others' checks move onto it. Where the kept line
is the narrower one, the wider line loses that clause only.

| Lines | What they share | Keep |
|---|---|---|
| L-ISO-033, L-UNT-016, L-UNT-013, L-AUD-018 | Open WebUI's tools never reach a runtime; a body that is not a JSON object is refused; what the relay drops is audited by kind and count. L-ISO-033 is the other three in one line. | L-UNT-016, L-UNT-013, L-AUD-018 |
| L-ISO-034, L-CNT-030, L-FIL-003 | No file's or image's bytes reach a runtime. | L-FIL-003 |
| L-ISO-018, L-EGR-011 | The admin API is only on the admin port; the approvals port answers 404 for every `/admin` path. | L-ISO-018 |
| L-ISO-017, L-OPS-001 | A command needs the admin token: 401 without, 403 for an agent's token. | L-OPS-001 |
| L-ISO-019, L-EGR-008 | The agent port's bind rule. | L-ISO-019 |
| L-ISO-035, L-EGR-016 | The runtime's tools are the gateway's MCP tools and nothing else. | L-ISO-035 |
| L-ISO-086, L-EGR-041, L-EGR-042 | Open WebUI's ways out and built-in tools are pinned off from one table, which the doctor checks. | L-ISO-086 |
| L-CRD-019, L-EGR-044, L-EGR-045, L-EGR-046, L-EGR-047 | Open WebUI's two content policies. | L-CRD-019 |
| L-ISO-030, L-ISO-031, L-EGR-048 | A person's Open WebUI key is limited to the chat and file routes. | L-ISO-030 (cli), L-ISO-031 (stack) |
| L-ISO-044, L-RUN-053 | A script past its deadline is stopped and the executor serves the next one. | L-RUN-053 |
| L-ISO-016, L-AUD-032 | Failed agent logins are limited per source; a valid token is still served. | L-AUD-032 |
| L-ISO-009, L-AUD-009 | Every refusal at the call boundary is audited with its fixed reason. | L-ISO-009 |
| L-ISO-007, L-APR-002 | Nothing the executor or a script reports (an `approved` mark) counts. | L-APR-002 |
| L-ISO-024, L-AUD-011 | A refused chat reaches nothing and writes one audit row with no content. | L-ISO-024 |
| L-ISO-010, L-EGR-002 | An agent can use only the features its entry grants. | L-ISO-010 |
| L-ISO-080, L-EGR-039 | Each adopted component is reached through one module. | L-ISO-080 |
| L-ISO-041, L-EGR-005 | Postgres is on database networks only, one per login. | L-EGR-005 |
| L-ISO-083, L-EGR-054 | Each Redis has one client on one network. | L-ISO-083 |
| L-ISO-047, L-EGR-017 | A browser container reaches only the gateway (CDP and the egress proxy). | L-EGR-017 |
| L-ISO-039, L-EGR-013, L-EGR-024 | A runtime is on two pair networks; Open WebUI reaches it only through the gateway's chat port. | L-EGR-013, L-EGR-024 |
| L-ISO-042, L-SEC-021 | The executor holds no secret. | L-ISO-042 |
| L-ISO-067, L-IDX-005 | The index never returns one owner's items to another. | L-ISO-067 |
| L-ISO-058 (last clause), L-CNT-034 | A forgotten fact is never recalled. | L-CNT-034 |
| L-ISO-051 (last clause), L-APR-059 | A login that isn't stored is refused before anyone is asked. | L-APR-059 |
| L-ISO-052, L-AUD-028 | Forgetting a stored login is audited first. | L-AUD-028 |
| L-ISO-053, L-SEC-048 | The live view opens only with its grant's secret, bound and expiring. | L-ISO-053 |
| L-ISO-055, L-CRD-017 | A wrong or expired grant gets one fixed answer. | L-ISO-055 |
| L-ISO-065, L-FIL-009 | A file reference works only for its owner's agents. | L-ISO-065 |
| L-ISO-066 (first part), L-FIL-010 | A file deleted in Open WebUI is gone at its next use. | L-FIL-010 |
| L-ISO-087, L-OPS-053 | An eval run leaves the household's agents and audit log untouched. | L-OPS-053 (S-073 and S-074 are the check its note says is missing) |
| L-ISO-089, L-CRD-052 | The operator's stylesheet is mounted read-only. | L-CRD-052 |
| L-ISO-020, L-OPS-035, L-EGR-031 | A strict stack carries no test relaxation and no test-only feature. | L-EGR-031 |
| L-APR-013, L-CRD-007 | The approval page's strict content policy. | L-CRD-007 |
| L-APR-011, L-APR-012, L-UNT-047, L-UNT-048, L-UNT-049 | Approval values are escaped and isolated, hidden characters marked, and an unlabelled argument raises the notice. | L-APR-011, L-APR-012 |
| L-APR-020, L-OTH-015 | An approval names the agent by display name with its id. | L-APR-020 |
| L-APR-028, L-APR-030, L-CNT-001 | An ask's stored arguments are erased on delivery, denial and expiry. | L-CNT-001 |
| L-APR-030, L-AUD-008 | A delivered outcome is audited as delivered and not run again. | L-APR-030 |
| L-APR-041, L-RUN-030 | A goal that reaches an ask waits and resumes once. | L-RUN-030 |
| L-SEC-044, L-RUN-036 | A call that asks for a login tells the agent how the card ended. | L-RUN-036 |
| L-SEC-025, L-OPS-028 | `sesh up` never regenerates a key the stack already uses. | L-SEC-025 |
| L-SEC-030, L-OPS-026 | Secret-store setup resumes and creates nothing twice. | L-SEC-030 |
| L-SEC-028, L-SEC-031, L-OPS-027, L-OPS-024 | One rotation at a time; `--yes` where people are signed out; stopped readers refused. | L-SEC-028 |
| L-AUD-016, L-OPS-059 | `sesh audit` checks every filter value before any SQL. | L-AUD-016 |
| L-AUD-019, L-CNT-037 | A model-channel call is one audit row with no content. | L-AUD-019 |
| L-AUD-020, L-MDL-012 | A text call too long for its model fails before it is sent and is audited. | L-MDL-012 |
| L-AUD-021, L-UNT-042, L-EGR-050, L-EGR-051 | An outside reply is read only under a limit; one over it is refused and audited. | L-EGR-050, L-EGR-051 |
| L-AUD-027, L-CRD-041 | Declining a card that asks is audited first. | L-CRD-041 |
| L-AUD-034, L-CNT-008 | The refusal alert is content-free, on the operator's topic. | L-AUD-034 |
| L-AUD-036, L-CNT-016 | A background run is audited before and after by ids only. | L-CNT-016 |
| L-UNT-017, L-RUN-010 | A posted result is the gateway's plain message; what the runtime added is dropped. | L-RUN-010 |
| L-UNT-028, L-RUN-026 | A goal's run gets the earlier record marked untrusted. | L-RUN-026 |
| L-UNT-029, L-RUN-038 | The status line comes from the record alone. | L-RUN-038 |
| L-UNT-030, L-RUN-028 | Every change says whether its reply confirms it; no browser change does. | L-RUN-028 |
| L-UNT-007, L-IDX-017 | Before a turn the profile and recall arrive together, no fact twice. | L-UNT-007 |
| L-UNT-024, L-UNT-025, L-FIL-004 | The files block before a turn, built from the chat's record, never from a message. | L-FIL-004 |
| L-UNT-046, L-CRD-013 | A card's icon comes from its kind, never from text. | L-CRD-013 |
| L-UNT-052, L-CRD-010 | A card's words can only be fixed text. | L-CRD-010 |
| L-UNT-053, L-UNT-054, L-CRD-011 | Outside text on a card goes through the one escape. | L-CRD-011 |
| L-UNT-056, L-CRD-008 | Every card with hostile text in every outside place passes the card check. | L-CRD-008 |
| L-UNT-059, L-CNT-026, L-CRD-030 | The memory note is a card with a count and no fact. | L-CRD-030 |
| L-UNT-061, L-EGR-028 | A feed address is http(s) with no user name or password. | L-EGR-028 |
| L-UNT-063, L-EGR-021 | `browser.open` refuses an address that is not http(s). | L-EGR-021 |
| L-CNT-013, L-FIL-023 | No file name or text in the audit log. | L-CNT-013 |
| L-CNT-014, L-FIL-022 | The operator's file commands print no file name. | L-CNT-014 |
| L-CNT-017, L-RUN-019 | A background run's notification names nothing. | L-CNT-017 |
| L-CNT-020, L-RUN-020 | A watched page is kept only as a digest. | L-RUN-020 |
| L-CNT-023, L-RUN-011 | A result's text is erased once posted. | L-RUN-011 |
| L-CNT-027, L-RUN-034 | A shown card is on the reply exactly once. | L-RUN-034 |
| L-CNT-028, L-OTH-021, L-OTH-022 | The profile is bounded and no tool clears the mark. | L-CNT-028 |
| L-CNT-029, L-FIL-025 | A download becomes a reference, never bytes. | L-CNT-029 |
| L-CNT-032, L-CNT-033, L-CRD-046, L-RUN-056 | While the person controls the browser the agent's calls fail; it learns that, never what. | L-CRD-046 (L-CNT-033 keeps its stack half) |
| L-CNT-035, L-IDX-014 | A forgotten fact leaves the index. | L-IDX-014 |
| L-CRD-025, L-RUN-033 | A show action succeeds wherever it is made (d20). | L-RUN-033 |
| L-IDX-006, L-OTH-020 | A near-duplicate memory is updated, not added. | L-OTH-020 |
| L-FIL-020, L-OPS-012 | The operator removes one owner's files, from Open WebUI and the index. | L-FIL-020 |
| L-OPS-010, L-OTH-043 | The operator pauses, resumes and cancels a schedule; the person is told. | L-OPS-010 |
| L-MDL-021, L-OPS-046 (one clause) | The doctor fails on an alias that doesn't answer or can't call tools. | L-OPS-046 |

77 groups. Merging them removes about 90 of the ledger's 705 lines.

## 3. Open questions

80 questions in eight sections, merged into 65, plus one known item
no section raised (question 1; the other is OPS 1, question 2). Each
says where it came from.

### Needs the owner (4)

1. **Constitution III says a new credential never arrives "through an
   agent or a chat"; a credential card is typed in a frame shown in the
   chat (ADR 0039).** (Known item; touched by SEC 6.)
   Proposed answer: amend the wording, not the design: "through a
   one-time form the person fills, on a page or a card the gateway
   serves, never through an agent or a chat message". The card is the
   gateway's page, in a frame Open WebUI cannot read (L-CRD-019), and
   nothing typed reaches a message, a runtime or a model (L-SEC-039).
   A PATCH amendment, with L-SEC-038 to L-SEC-040 as its checks.
   `needs the owner`: it changes the constitution's words.

2. **The constitution says `sesh doctor` refuses to run below pinned
   minimum versions of security-relevant components; no list and no
   check exists (L-OPS-052).** (OPS 1; known item.)
   Proposed answer: build it rather than drop the line: one table of
   minimums in the shared types (Docker and Compose, and the image of
   each adopted service) and a doctor check that fails first, naming
   the component and its minimum. The other choice is to remove the
   sentence, which principle X allows only by amendment.
   `needs the owner`: either a new refusal for the operator or a
   constitution change.

3. **Does d19 hold for an ask made in a schedule's or a goal's run,
   and for a site login that isn't stored in a schedule's run?**
   (APR 2, RUN 4.) d19 speaks of "a chat's run". The contract is
   general: any run ends `Waiting(AskId)` and a yes starts a run
   `StartedBy::Answer` (§6, §7), and `NeedCredential` is an asking
   effect in any run.
   Proposed answer: the contract's reading, with a goal resumed by its
   own next run as today (L-RUN-030). It is one rule for every run.
   What a person would see change: a schedule's run that lacks a login
   posts a login card instead of telling the agent the operator's
   command (G-275), and after a late yes they get a run's result where
   today the gateway posts "You approved …" (L-APR-040).
   `needs the owner`: it changes what a person sees, and the ADR's
   sentence and the contract differ.

4. **Are the four names `web`, `wiki`, `weather` and `places`?**
   (UNT 7.) d14 calls them "proposed, still open"; `tasks.md` T026
   already builds on them.
   Proposed answer: yes, with `inject-web`, `inject-wiki`,
   `inject-weather` and `inject-places`. That weather needs its own
   task is settled (ADR 0043 consequences; AGENTS.md's rule for every
   connector).
   `needs the owner`: tool names are what an agent calls and what the
   operator writes in the agents file; d14 left them to be closed.

### Implementer (38)

5. **Does the kernel audit a refused action of a person or the
   operator, and is "audit first" required for commands?** (ISO 4,
   OPS 2.) Audit first is settled: §4 step 5 holds for every actor.
   Proposed answer: refusals too, as for an agent (L-ISO-009), once the
   actor is known (a valid grant acting on another's id; the admin
   token with a bad argument). A wrong or expired grant is bounded as
   failed logins are (L-AUD-033), so a flood cannot fill the log.
   `implementer`: it adds audit rows and removes none.

6. **What proves "only the owner may approve" (P-008)?** (ISO 5.)
   Proposed answer: a kernel negative test: another person's valid
   grant and Open WebUI account cannot answer the ask (L-APR-038's
   binding), beside the secret's check. Principle X asks a negative
   test for each isolation rule. `implementer`.

7. **Is the per-owner account in Paperless and Miniflux still proved
   on a stack?** (ISO 6.) Proposed answer: yes, one step each, already
   lines L-IDX-023, L-FIL-026 and L-EGR-026: an adopted service's own
   scoping is what d23 keeps a stack for. `implementer`.

8. **Do the executor's stubs still carry approval flags (P-017)?**
   (ISO 8.) Proposed answer: no flag; the stub's descriptor is
   generated from the declaration and the gate is the kernel's alone
   (§4 step 4), so there is nothing to go stale. L-ISO-007 keeps
   "nothing the executor reports is trusted". `implementer`.

9. **Is the chat an answer's run posts into checked to be the owner's
   own?** (ISO 10.) Proposed answer: yes, by the rule a goal's chat
   follows (L-ISO-076): a stored chat id is used only if it is one of
   the owner's chats, else the main chat. Posting is one path in the
   core (§6). `implementer`.

10. **Does collecting an outcome by repeating the identical call stay
    beside the notice?** (APR 1.) Proposed answer: yes. §4 says the
    stored call runs on the answer "as today (ADR 0018)"; d19 adds a
    way to carry on and removes none. L-APR-030 and L-APR-031 keep
    "once" across both. `implementer`.

11. **Is the run part of a call's identity?** (APR 4.) Proposed
    answer: no: agent, action, canonical arguments and what the gate
    read, as ADR 0018 has it. The same call from a goal while a chat's
    ask is pending returns that ask's state, so the person is not asked
    twice. `implementer`.

12. **Whose are standing rules, `sesh policy`, `sesh audit`,
    `sesh secret` and the core's own admin routes?** (APR 5, SEC 9,
    EGR 8.) §11 settles the CLI's own commands: they are not features
    and stay. Proposed answer for the rest: `sesh audit` joins that
    list (it reads the database, not the gateway); `policy` and the
    core's routes (version, model check, the supervisor's) are declared
    by the core in the same shape as a feature's commands, so the
    generic client serves them, the 404 conformance test covers them
    and their words are printed for review. `implementer`.

13. **Does the legacy `approved` state survive?** (APR 6.) Proposed
    answer: no: the upgrade step (T035) ends any such row as expired
    and drops the state; that clause of L-APR-028 becomes `gone`.
    `implementer`.

14. **Is "Always allow" an answer to the ask or a second action?**
    (APR 7.) Proposed answer: one answer of the ask, with a scope. Asks
    and rules are both the core's (§1 `policy/ approvals/`), so it is
    the person's answer under d5 and constitution V; L-APR-048 keeps
    the order (rule saved, then decided). `implementer`.

15. **What happens to a background run when approvals are
    unavailable?** (APR 9.) Proposed answer: what happens in a chat:
    the call is refused as an error (L-APR-033) and the run goes on to
    its own end; a schedule's failure count and a goal's retries apply
    unchanged. `implementer`.

16. **Which audit texts and method names are a kept interface?**
    (APR 10, SEC 10, UNT 3.) Proposed answer: with one action for all
    surfaces (d4) a row is feature, action and actor; names such as
    `memory.page.edited` go. The kernel's reason texts the eval and the
    doctor read (`attempted`, `approval pending`, `approved`, the
    delivered outcome) become constants in the shared types that both
    sides use. `implementer`.

17. **Does the eval's file audit sink stay?** (SEC 2.) Proposed
    answer: no. §5 gives the eval gateway a Postgres and says every
    store is written once; the eval reads that database as its admin.
    L-AUD-012 becomes `gone`, and ADR 0006's sink is noted as replaced
    in ADR 0043. `implementer`.

18. **Can a declaration ask for less than DELETE on its tables?**
    (SEC 4, second half; the first is question 45.) Proposed answer:
    yes, and none is the default: `sesh up` grants what a step names,
    and the core's audit, approvals and forms tables keep no DELETE
    (L-AUD-013, L-AUD-014). `implementer`.

19. **Does the "can't be attributed" marker stay (L-AUD-035)?**
    (SEC 3.) §4's `Actor::Agent` carries a run. Proposed answer: keep
    the marker wherever the kernel cannot tell the run for certain (the
    runtime is stateless and untrusted), and write its test either way;
    dropping it would claim more than the gateway knows. `implementer`.

20. **After a credential card, who tries the call again, and how
    often?** (SEC 5, second half; CRD 9.) Proposed answer: provided
    within the hold, the same reply says so and the script retries
    once; provided later, the answer's run carries the notice and
    retries there; declined in time is said in that reply. Once stays
    the rule. `implementer`.

21. **Is a negative check wanted that another identity is refused by
    the secret store?** (SEC 7.) Proposed answer: one stack assertion
    (a read with no login is refused) in the secrets stack test;
    principle X asks a negative for an isolation rule. `implementer`.

22. **May a feature's secret handle write, and does a declaration say
    which credentials are per person?** (SEC 6.) Proposed answer: the
    handle reads, and removes a per-person credential only through a
    declared action; storing is only the core's form (constitution
    III). `credentials` gains a per-person or shared mark, which gives
    L-SEC-042 its conformance check. `implementer`.

23. **Is a scan for secret values in the repository wanted?** (SEC 8.)
    Proposed answer: yes, a `make check` guard for key-shaped values
    beside `no-instance-data`: the constitution promises no secret in
    any repository and principle X wants a check. `implementer`.

24. **Should the one end-to-end chat assert the memory block?**
    (UNT 2.) Proposed answer: the kernel and feature tests are the
    check; the end-to-end chat may add one assertion that the header
    arrived, at no extra start. `implementer`.

25. **Should conformance read the gateway's log and notifications as
    well as the audit log?** (UNT 4.) Proposed answer: yes: the
    documents promise all three (L-CNT-011, L-CNT-013, L-CNT-016), so
    the "leaks no content" walk captures the log and the faked ntfy
    too. `implementer`.

26. **When is the agent told a card was shown or dropped, and in what
    words?** (UNT 8, RUN 9, CRD 2 second half.) §7 gives the core's
    fixed words (`shown`, `asked`, `dropped: nobody is there`).
    Proposed answer: said in the call's own result. A background run
    cannot know yet whether it will post, so there the words are
    conditional ("shown with this run's result, if it posts one"); d20
    gets that reading. The words name nothing. `implementer`.

27. **Are per-turn limits per run?** (CRD 3, CRD 4.) §7 settles cards:
    once per kind a run, within the per-reply limit. Proposed answer:
    the same for files' limits and for credential cards: per run, for
    every kind of run; a goal is bounded by its number of runs.
    `implementer`.

28. **Where does real Chromium run, and are the person-protecting
    browser rules also tested on a fake?** (UNT 9, EGR 3.) Proposed
    answer: real Chromium in the stack tier only, where G-456's cases
    move so they no longer depend on `SESH_TEST_CHROME`; "no typed
    value in a snapshot" and "a download is a reference" also get
    feature tests on a faked CDP end. Not the eval's browser: the eval
    tier is the model's behaviour (d23). `implementer`.

29. **Does the audit keep any argument by name?** (CRD 5.) Proposed
    answer: the one redactor stays, private by default with its short
    verbatim list (ADR 0016, L-CNT-002); no declaration can widen it,
    and conformance checks that no argument holding words has a
    verbatim name (L-CNT-004). §13's "no argument's value is in the
    audit log" is read as content planted by the test. `implementer`.

30. **Should `THEME_VARS` and the approval page's sample be one
    constant each?** (CRD 6.) Proposed answer: yes, in the shared
    types; G-254 and G-241 become `construction`. `implementer`.

31. **What keeps a deleted memory out of the index once the core's
    schema names no feature (`memories_leave_index`), and does
    `mirror_all` survive?** (RUN 6, RUN 7.) Proposed answer: the action
    removes the item through `cx.index` in its own transaction (d17);
    the trigger moves into memory's own schema step, calling a function
    of the core, so a row deleted by hand still leaves the index.
    `mirror_all` stays only as what `sesh library rebuild` and the
    upgrade's backfill run. `implementer`.

32. **Who owns quiet hours and the notification limits?** (RUN 5.)
    Proposed answer: the core: it applies them to every background
    run's notification. It supplies the settings block that the
    schedules card shows, so the person sets them where they do today
    and no tool reads them (L-RUN-008). `implementer`.

33. **Does the runtime still tell recalled facts from the profile in
    its budget?** (RUN 8, second half; the first is question 53.)
    Proposed answer: no: the gateway's context is one block within the
    runtime's memory share; memory's hook orders its own text, profile
    first, so a cut drops recall first. `implementer`.

34. **Is a guard wanted that reads the ledger?** (EGR 1.) Proposed
    answer: yes, with T037: a `make check` guard that fails on a line
    naming no test or a test that does not exist. It is principle X's
    own check (L-OTH-002, L-OTH-003). `implementer`.

35. **WebSockets through the egress proxy have no test (P-062): add
    one or narrow the promise?** (EGR 4.) Proposed answer: add one
    stack step (a page's WebSocket to a home-network address is
    refused). Narrowing would weaken a guarantee and need the owner.
    `implementer`.

36. **Is the public-address rule the kernel's or the feeds feature's?**
    (EGR 6.) Proposed answer: the rule is one function of the core
    (L-EGR-020, used by two features). Feeds calls it on an argument,
    since the gateway never fetches the address, so L-EGR-027 stays a
    `feature` test. `implementer`.

37. **Who owns the egress proxy?** (EGR 7.) Proposed answer: the
    browser feature owns its logic and tests (L-EGR-019, L-EGR-022; d8:
    a thing one feature uses stays in it); the core binds the port
    (§1 `ports.rs`) for the feature that declares it. `implementer`.

38. **Can a declaration say an action must never be a tool?** (CRD 7,
    EGR 9.) Proposed answer: `Surfaces` (§3) is the mark. The rule is
    held by a test in the feature that owns the action (pause, extend,
    quiet hours, unmark the profile), and L-RUN-008's conformance line
    lists them; no second mark. `implementer`.

39. **Is "people reach sesh over Tailscale only" checked enough?**
    (EGR 10.) Proposed answer: yes: sesh's part is that nothing is
    published beyond loopback (L-EGR-012) and the doctor's phone-setup
    checks (L-OPS-046). The host's Tailscale configuration is outside
    what a stack test can start; the line's note should say so.
    `implementer`.

40. **What is an operator's change to the person and to the agent?**
    (OPS 4.) Proposed answer: to the person an informing effect in the
    core's words, posted by the core as today; to the agent nothing,
    as with a person's change on a card (d13): it sees the new state
    at its next read. `implementer`.

41. **Does every card get an operator's link command, and what is the
    link's lifetime?** (OPS 5; ISO 3, second half.) Proposed answer:
    grants are the core's (§8). A link is a command only where a
    feature declares one; only memory does. Its 24 hours
    (`LINK_SECS`) is written into the declaration as that link's
    lifetime. `implementer`.

42. **Is 401 against 403 part of the guarantee?** (OPS 7.) Proposed
    answer: yes, as L-ISO-017 has it: only an agent's token on the
    operator's surface is a refusal that counts toward the alert
    (L-AUD-034). `implementer`.

### Settled (24)

43. **Does the CLI validate feature names itself?** (ISO 1.)
    Answer: no. d25: the CLI and the eval learn the list of features
    from the gateway.

44. **Where does the identity block's memory paragraph go?** (ISO 2.)
    Answer: into memory's declaration. §2: `about` is what agents are
    told a feature's tools are for; d2: no core code names a feature.

45. **Who writes a feature's tables and grants?** (SEC 4, first half.)
    Answer: `sesh up`, from the steps the gateway image prints, adding
    row-level security and the grants itself (d25, §5). The gateway's
    role owns no table.

46. **Which grant lifetimes are the rule?** (ISO 3, first half.)
    Answer: the code's, each card keeping its own (d20; §8 `lifetime`):
    memory and logins cards one hour (`my_memories::CARD_SECS`), a
    credential card fifteen minutes (`credential_card::CARD_SECS`), the
    schedules card 30 days.

47. **Should the stack assert that a runaway script's executor comes
    back?** (ISO 7.) Answer: it does: L-RUN-053 (S-050, S-052).
    L-ISO-044 merges into it.

48. **Are the component map and `SHOWN_READERS` derived or written by
    hand, and which tier is `principles.rs`?** (ISO 9, UNT 10.)
    Answer: by hand, on the new paths, with the layer test added
    (`tasks.md` T032; ADR 0043 consequences). It stays `cli`.

49. **Is the hourly limit on asks applied?** (APR 3.) Answer: yes:
    `approvals/mod.rs` refuses at `per_hour` as at `pending_max`. It
    stays; only its test is missing (add it to L-APR-037).

50. **Can an action that asks have no words?** (APR 8.) Answer: no.
    §3: `Ask::Always` and `PerCall` take a `Prompt`. The plain
    fallback remains only for a stored ask whose action is gone.

51. **Are audit rows written inside the action's transaction?**
    (SEC 1.) Answer: no. §4 step 5: on the audit's own connection,
    before the transaction opens; a failed write stops the action.

52. **Is the hold for a credential card the approval's hold?** (SEC 5,
    first half.) Answer: yes. §7: an ask of either kind holds briefly,
    then the run ends `Waiting`.

53. **Does `recall.js` go, and who bounds a hook's text?** (UNT 1;
    RUN 8, first half.) Answer: its memory call goes; the runtime asks
    the gateway for "this turn's context" and the core bounds each
    block under its header (§12, T012).

54. **Are erasure on delivery, denial and expiry checked?** (UNT 5.)
    Answer: yes: L-APR-028 and L-APR-030.

55. **Does a chat's run leave a record with content?** (UNT 6,
    RUN 10.) Answer: a record, with no summary: "the person saw the
    chat" (§6). It is kept and pruned as any run's.

56. **Is there a tier for the core's parts outside the action path,
    and for tests that are none of the five?** (CRD 1, RUN 1, EGR 2.)
    Answer: `core` and `cli`, as `ledger.md` defines them; §13 runs
    "kernel / core" as one tier. Lines filed `kernel` with "core:" in
    their note are `core`.

57. **Does a show action work outside the owner's chat?** (CRD 2,
    first half.) Answer: yes (d20). AGENTS.md follows in T036; the
    older ADRs stand as history.

58. **Whose grant opens a goal's login card?** (CRD 8.) Answer: the
    core's. §7: `NeedCredential` is an ask the core delivers; a
    handler issues no grant.

59. **Is the network test enough to show no agent reaches a person's
    page (L-CRD-031)?** (CRD 10.) Answer: L-ISO-055 already refuses an
    agent's token on every card route; conformance repeats it for
    every declared card.

60. **Where is a model-channel purpose declared?** (RUN 2.) Answer: by
    the feature: §4's `model` handle takes "its declared purposes".
    The `Feature` struct in §2 has no field for them yet; T018 is
    where that is added.

61. **May a goal be started from an answer's run?** (RUN 3.) Answer:
    no. §3: a tool surface says in which kinds of run it is offered
    ("a chat's run only"), and `StartedBy::Answer` is not a chat.

62. **Who reads a watched page?** (EGR 5.) Answer: the gateway,
    through the agent's own browser: ADR 0029 d6 and
    `schedule/watch.rs` say the same thing. After the change, through
    the browser feature's declared interface (d1).

63. **Are the doctor's per-feature checks declared by features?**
    (OPS 3.) Answer: they are deleted (T031); the doctor reads the
    supervisor's one admin route (d18, §10).

64. **Is there a schema step that moves existing data?** (OPS 6.)
    Answer: yes: §6 "a schema step renames them", T035 tests the
    upgrade from schema 10.

65. **Is "the CLI holds no credential the household gateway accepts"
    about the eval only?** (OPS 8.) Answer: yes: ADR 0006 says it of
    the eval harness. The admin token is the operator's (constitution
    I).

66. **Who is the owner of a core self-check, and does a feature
    declare its settings?** (OPS 9, OPS 10.) Answer: `Actor::Core`,
    the only actor that may work across owners (§4, §5); a handler
    sees "its own section only" of the settings (§4). Left to the
    implementer: `sesh` is not a reserved user name today, and a check
    that runs as owner `sesh` needs it to be.

Counted: 4 `needs the owner`, 38 `implementer`, 24 settled, 66 in all.

## Decided while porting memory (T017, T018)

- **31**: no trigger. An action removes a fact's index item through
  `cx.index` in its own transaction; `mirror_all` and the backfill job
  are gone, and `sesh memory reindex <owner>` (`Index::held`) brings the
  index in step when asked (L-IDX-015).
- **33**: one `[memory]` block, profile first, then recall beyond it;
  the core's cut drops recall first.
- **38**: `Surfaces` is the mark: `mark`, `unmark`, `edit`, `list`,
  `forget_all` and `reindex` are commands (and buttons), never tools;
  memory's test holds it.
- **40**: an operator's change tells the agent nothing and the person
  nothing; memory's history records it as the operator's.
- **41**: not built yet. The core serves no full page and no command
  issues a card's grant; `sesh memory link` is gone until the schedule
  feature (T024) needs the same (L-OPS-007 waits).
- **16**: by construction: a card's change is audited as the action it
  runs (`memory.forget`, actor `person`); `memory.page.*` is gone.
- **66**: a feature declares its settings (`Feature::settings`: numbers
  with defaults and bounds); the core checks the operator's section and
  `cx.settings` reads it.


## Decided while porting library and files (T019, T020)

- **27**: per run, for every kind of run. files counts each write, make
  and hand-over of a run in `files_uses` (by the run's id) against its
  `per_run` setting (L-FIL-012); a goal is bounded by its number of
  runs.
- **29** (CRD 5): the one redactor and its verbatim list stay; no
  declaration widens it. files' arguments name no `name` (`filename`),
  and its declaration test says so; its file ids are `id`, kept
  verbatim (an id, never content).
- **RUN 2**: a feature declares its own purposes (`Feature::purposes`);
  files' `read-image` and `describe-file` are statics in its folder, and
  the core names none.
- **OPS 9**: no scratch owner. `sesh library check <owner>` runs the
  fixed question set in that person's index under the library's own
  kind (`library-check`), which no agent's search reads
  (`Options::leave_out`); it expires within the hour if a check is
  never finished. It takes two runs: vectors are the core's deferred
  work, and no model call follows a write in an action.
- **OPS 3**: the doctor's `search` and `files` checks are retired with
  `sesh search` and `sesh files`; a feature's health is the CLI's
  question (T031), and the supervisor's report holds deferred work that
  is stuck.
- **Where a person's files are**: the core's (`core/refs.rs`, the
  `Shelf` seam on Open WebUI, ADR 0043 d8, d9); a feature that declares
  `shelf` reaches them through `cx.files` as the person. Attaching a
  file to a reply or a posted result is the core's
  (`Kernel::attachments`), for a reference that names a stored file.
  The relay and the core's Open WebUI seam use Open WebUI's own word
  `files` as a string; the principles test lists where
  (`CHAT_APP_WORDS`).

## Decided while porting schedule (T024)

- **32**: the core owns quiet hours and the limits and applies them;
  the schedule's card and `sesh schedule notifications|set_notifications
  <owner>` show and set them through `cx.notify_settings()` and
  `cx.set_notify_settings()`, which no agent's call may use. An ask
  always rings (d31). A schedule's results wait for quiet hours to end
  unless the person chose, with their yes, "It may notify me during
  quiet hours" (`Prompt::choices`, a `Flag` no argument ticks, read
  from `cx.chosen`); then its results ring through them
  (`Posting::PostRinging`), under the results switch and the daily
  limit still. The schedule's card shows it and changes it (`ring`,
  `hush`), as does the operator (`sesh schedule ring|hush <owner>`); no
  tool does.
- **38**: `Surfaces` is the mark: `pause`, `resume`, `extend`, `run`,
  `ring`, `hush`, `notifications` and `set_notifications` are commands
  (and card buttons), never tools. `schedule.cancel` is also an agent's
  tool, in the person's chat only (`ToolIn::ChatRun`): it always asks
  the person, with no standing rule, naming the schedule by its stored
  name, request and timing (`Prompt::about`, read from its row, shown
  as outside text), and cancels only on their yes. The card's button
  and `sesh schedule cancel <owner>` cancel without asking (d5). The
  schedule's test holds it.
- **40**: an operator's change to a person's schedule is told to the
  person, as a note in the schedule's chat with its card (L-OPS-010);
  the agent is told nothing. A person's own change on the card is no
  note.
- **57**: `schedule.show` is a read offered in any run (d20), whatever
  the older "only in the owner's chat turn" says.
- **62**: until the browser is a feature (T023), the gateway reads a
  watched page itself, through the core's public-address rule
  (`Hosts::Public`), as plain text, keeping only its digest.
- **The approval's choices**: the core's (`Prompt::choices`,
  `cx.chosen`); `schedule.propose`'s one choice is where results go.
- **Notes**: a feature's own fixed words in the person's chat
  (`cx.tell`), the core posting them like a result; a schedule's end,
  extension offer and pauses are notes.

## Decided while porting goal (T025)

- **61**: a goal starts only in a chat's run (`ToolIn::ChatRun`); an
  answer's run is not one.
- **3** (for the goal, as the contract reads d19): a goal waiting on an
  ask is resumed by the core's follow-up run on a yes; declined or
  expired, it carries on by itself at the next pass (`cx.waiting`), its
  next run told the outcome as a notice. A site login it waits on is
  the same: provided, the follow-up; declined, it carries on.
- **15**: a goal's run whose call is refused for approvals being down
  goes on to its own end; a failed run is retried `retry` times.
- **A goal's status** covers every run of the goal (the core computes
  it so for a goal's posted result; `cx.record_status` for its card and
  `goal.status`), never the agent's reply.
- **Words**: the feature, its tools, tables, card and command are
  `goal`; the identity block's background kind says "a run toward a
  goal".

## Decided while porting browser (T023) and the test features (T027)

- **28**: real Chromium runs in the stack tier: the gateway's own
  `crates/sesh-gateway/tests/browser_chrome.rs`, run with the
  `sesh-browser:dev` image by `browser_chrome_stack` (CI's stack
  matrix); without the image or Docker it fails. The person-protecting
  rules also have feature tests on Chromium faked at the seam
  (`browser/tests.rs`): no typed value echoed, a download a reference,
  an approved click only on the page shown.
- **35**: a step added, not the promise narrowed: a page's WebSocket to
  a home-network address is refused (`browser_chrome.rs`).
- **36**: the public-address rule and its resolution are one function
  of the core (`outside::public`, `outside::pinned`), used by
  `Hosts::Public` and the egress port alike. Feeds still call the rule
  on an argument.
- **37**: the egress port is the core's (`core/egress.rs`; `ports`
  binds it on each agent's container network): it is what any session's
  container goes out through, and it names no feature. Its tests are
  core unit tests (L-EGR-019, L-EGR-022).
- **62**: a watched page is read by the gateway through the core's one
  way out to the public internet, under the same rule and resolution as
  the egress port; not through the browser feature, which a schedule
  would have to name (d1), nor through an agent's browser container,
  which a watch doesn't need. L-APR-054's "needs the agent to hold the
  browser feature" no longer holds.
- **A gate that reads** (`Ask::Reading`): a site's first login asks,
  later ones don't, read from the browser's own `browser_sites` before
  the gate, as a `check` is. A login that isn't stored asks for one on
  the credential card instead, with nobody asked to approve it.
- **What the person sees is in the arguments**: `browser.click` never
  submits a form; `browser.submit` names the site and the button,
  `browser.upload` the file, the site and the field; each is checked
  against the live page (and the reference) before anyone is asked and
  again before it acts (L-APR-006, L-APR-008), so no page target is
  stored with an ask.
- **Which sites have a login** is the core's (`site_logins`, by
  feature), recorded by the credential card; a card for a stored login
  can forget it. An action run by the person or the operator that asks
  for a login gets the credential card (in place, or its address
  printed): `sesh browser login` is the generic `sesh browser add_login
  <owner> --site <site>`.
- **The live view** is the core's own card with its stream; control,
  its notice and its audit are the core's (`core/sessions.rs`); input
  is audited as counts by kind when control returns.
- **T027**: the stack tier and the eval need features built into the
  gateway binary, which the core's `probe` (test builds only) is not:
  `testgate` (an action that always asks, scoped by its note) and
  `testcred` (a read with the install's `TOKEN`, sent to the test
  upstream) are kept as they were, in `features::TESTS`, served only by
  `features::registry(true)` when `SESH_GATEWAY_TEST_FEATURES=1`
  (stub mode's relaxations and the eval). No production registry holds
  one.

## Decided with the CLI (T031, T032)

- **12**: `sesh audit` stays the CLI's own (it reads the database as
  its admin). Standing rules are the core's commands, `rules` (`list`,
  `allow`, `deny`, `revoke`), listed in `/admin/commands` beside the
  features' and run by the same generic client (`sesh rules allow
  <owner> --action …`); `sesh policy` is gone. The core's own reports
  (`/admin/version`, `/admin/supervisor`, `/admin/model/check`,
  `/admin/secret-store`) stay routes the doctor reads, not commands.
- **OPS 6** (the schema's steps): no step moves older data (d30). `sesh
  up` takes the steps from `sesh-gateway schema`, records each in
  `schema_steps` by part and number, and applies only those not
  recorded; `SCHEMA_VERSION` is 1. A new step of a feature is applied
  by the next `sesh up`, after a backup.
- **An install's admin password** (L-OPS-013): rotated install-wide
  through the feature's own seam (`Credential::rotate`, the core's
  `POST /admin/credentials/<feature>/<name>`), the `Cx` the install's
  (owner `sesh`, which owns no rows).
- **What the CLI still names**: the browser's session container (an
  agent granted `browser` gets its image, network and profile), stub
  mode's relaxations of `browser` and `news` settings, and its home for
  `weather` and `places`; `principles.rs` lists each
  (`CLI_NAMES_A_FEATURE`).

## Closed (T037)

Every line of the ledger now names its check in `checks.md`
(`crates/sesh-cli/tests/stack/main.rs::every_line_of_the_ledger_names_its_check`
holds it), the eighteen real gaps of section 1 among them. What remains
is decided here, or a follow-up with its reason.

**Needs the owner, decided:**

- **1** (constitution III's wording): amended in constitution 2.3.0 as
  proposed ("never through an agent or a model").
- **2** (pinned minimum versions): built (T038, ADR 0043 d28;
  constitution 2.3.0 names `MINIMUM_VERSIONS` and the doctor's check).
- **3** (d19 in a schedule's or a goal's run): the contract's reading,
  one rule for every run (`schedule/tests.rs::a_scheduled_runs_ask_is_followed_up_unless_a_later_run_has_begun`,
  `runs/tests.rs::a_background_run_waits_on_a_login_and_its_follow_up_starts_once_it_is_provided`).
- **4** (the four names): `web`, `wiki`, `weather` and `places`, with
  their `inject-` tasks (ADR 0043 d14 names them).

**Implementer (5 to 42):** decided by the code as ported, each in the
"Decided while porting" sections above where it differs from its
proposed answer; the ledger lines each touches name their checks in
`checks.md`.

**The upgrade halves** of L-OPS-040, L-OPS-042 and L-OPS-043 are retired
under d30, and L-MDL-023's bound at the router's 120 s timeout stands
(both the owner's, 2026-12-05). L-OPS-036 and the upgrade clauses of
L-ISO-001, L-EGR-004 and L-SEC-025 are retired under d30 with T035
(`checks.md`, "Built as if fresh").

**Gaps, settled:**

- **A file attached to a reply, end to end**: `household`
  (`a_file_through_open_webui`: a handed-over file ends on the reply's
  message in Open WebUI's chat record, the owner's byte for byte, and
  another person's session gets none; L-FIL-015), with
  `files/tests.rs::a_background_runs_hand_overs_ride_on_its_posted_result`.
- **At most three credential cards a reply** (L-CRD-037): decided that
  a login card is an asking effect, added once a host a run and never
  counted against `per_reply` (an ask is never held back by a limit:
  `runs/tests.rs::a_card_is_on_a_chats_reply_once_and_within_the_limit`).
  One card a host a run bounds it by the hosts a run touches; the fixed
  three is not kept. The owner confirmed this for now (2026-12-05); a
  cap, or one card for several hosts, may be revisited later.
- **The `Runs` text on a schedule's ask** (`schedule.cancel`'s `about`):
  the gateway's own words for the stored trigger reach the card as
  `Outside`, so they are escaped and never a control or a link. Drawing
  them as `Words` needs `about!` to carry typed words; not worth a core
  change for text the gateway wrote itself. Decided: stays `Outside`.

**Follow-ups, each with its reason:**

- **T040**: done. `file-filed` files a document by reference and sets
  the `pasted` check (`eval/suite.rs`, `eval/score.rs`).
- **L-CRD-023** (a schedule's or goal's card moving to the newest post
  instead of repeating): not built; each post carries its own card,
  which shows the same state. `household` asserts no two posts in a row
  carry it today because a run's post is the only one. Moving needs the
  core to edit an earlier message in Open WebUI, a new use of the chat
  key.
- **L-RUN-015's "from then on"**: a schedule's chat is what the person
  approved and is not rewritten; the core tries it at each post and
  falls back to the main chat when it is gone, which reaches the same
  chat every time. Recording the fallback would change an approved
  value; left as it is.
- **The eval against the real router**: done (ADR 0043 d34). The
  harness's calls already went through the household's LiteLLM in
  `strict`, but the eval gateway's model channel went to the stub
  directly. `eval_stack`, a CI job beside the other groups, runs the
  suite with `SESH_EVAL_ROUTER=own`: the eval project's own LiteLLM,
  configured and keyed by `sesh up`'s code, between the harness and the
  model channel and the stub, passing and failing; `strict` keeps one
  run through the household's router (L-ISO-087). Not done: a run on a
  real chat model, which would score that model, not sesh.

