# Research: Policy core

## R1. Where the decision is made today, and the one decision point

**Today** (`crates/sesh-gateway/src/calls.rs` `gate()`), a call asks when either of these holds:
- its descriptor says `requires_approval` (mail.send, calendar.create, feeds.add, testgate.act);
- the connector's `may_ask(method)` is true and `asked()` returns `Some`. This is the browser: a submitting click, a first login per site, and every upload.

The gate then:
1. looks up an earlier identical request;
2. runs the connector's pre-check;
3. asks the person.

**Decision**:
- **`gate()` keeps that shape,** with one step added. Once a call is known to ask (and the earlier-request lookup and the pre-check are done), it calls `policy::decide(gw, &cx, &action, &scope)`. That returns:
  - `Allow { rule }`: the call runs now, audited as "allowed by rule {id} (v{n})";
  - `Deny { rule }`: refused with "denied by your rule {id}";
  - `Ask { offer }`: asked as today, with the page's Always allow choices in `offer`.
- **A call that doesn't ask today is never touched.** Its default is allow, and rules don't apply to it, so FR-003 holds by construction.
- **Pre-checks run before rules.** A call that could never be granted (a feed on a private address) is refused before any rule is consulted, as today.

**Rationale**: It's one decision point (FR-006) with the smallest change to a path that 012 and 013 already secure: the stored call, its fingerprint, and the audit before effect.

## R2. Connectors declare their policy

**Decision**:
- **A new required trait method** (ADR 0019's `Connector` trait): `fn policies(&self) -> &'static [Policy]`.
- **Each `Policy` row has:**
  - `action`, such as `"mail.send"` or `"browser.submit"`;
  - `methods`, the methods it covers;
  - `scope: &[ScopeField]`;
  - `default`: `Allow`, `Ask` or `AskDynamic` (the connector's `asked()` decides);
  - `standing: bool`, whether Always allow and Always deny are offered;
  - `repeat_safe: bool`.
- **A connector names the action of an asking call:** `fn action_of(&self, method, asked: &Asked) -> &'static str`. The browser's click is `browser.submit` when `asked()` says it submits; otherwise it doesn't ask.
- **A connector gives the scope values of a call:** `fn scope_of(&self, action, args, asked) -> Scope`.
  - mail: the lower-cased To, Cc and Bcc addresses;
  - calendar: the guests;
  - feeds: the URL's host;
  - browser: the target's host (`asked.target`) or the login's site.
- **The rows, as in #55's agreed design:**

| Connector | Action | Methods | Scope | Default | Standing | Repeat-safe |
|---|---|---|---|---|---|---|
| mail | mail.send | send | recipient (Address) | Ask | yes | no |
| mail | mail.draft | draft | — | Allow | — | no |
| calendar | calendar.create | create | guest (Address) | Ask | yes | no |
| feeds | feeds.add | add | site (Host) | Ask | yes | no |
| docs | docs.upload | upload | — | Allow | — | no |
| memory | memory.remember, memory.forget | remember, forget | — | Allow | — | no |
| browser | browser.navigate | open, type, click (not submitting) | — | Allow | — | yes |
| browser | browser.submit | click (submitting) | site (Host) | AskDynamic | yes | no |
| browser | browser.login | login | site (Host) | AskDynamic (first per site) | yes | no |
| browser | browser.upload | upload | site (Host) | Ask | **no** | no |
| testgate | testgate.act | act | note (Exact), tests only | Ask | yes | no |
| reads | each read method | each | — | Allow | — | yes |

- **Tests:**
  - every `Effect::Change` method (from 013's `effects()`) is covered by exactly one row (FR-002);
  - a row's `Ask` or `Allow` default matches the descriptor's `requires_approval` and `may_ask` (FR-003).

**Rationale**:
- Declaring rows next to `effects()` keeps a connector's whole policy in one place, the comment on #55 asked for that, and the test makes it impossible to forget.
- `testgate` gets a scope so the stack tests can exercise rules without Google.

## R3. Matching

**Decision**: There are three kinds of scope field:
- **Address:** an exact address (lower-cased, trimmed), or `@domain` (the address's domain equals it). Every address in the call must match at least one value in the rule. A call with no addresses is matched only by a rule that says "none".
- **Host:** an exact host (lower-cased, without a trailing dot), or `*.host` (the host or any subdomain).
- **Exact:** the string as it is.

Matching is byte comparison after normalisation. There's no Unicode folding, so look-alike characters never match (the approval page already marks them, ADR 0018).

**Rationale**: FR-005. These are the simplest semantics a person can predict from the page's wording.

## R4. Rules and their storage

**Decision**:
- **A Postgres table, `policy_rules`, in the gateway's database.** Its columns:
  - `id`;
  - `owner`, and `agent` (NULL means all the owner's agents);
  - `action`, and `scope` (jsonb, field → values);
  - `effect` (allow or deny);
  - `expires_at`, `created_at`, `created_via` (page or cli), `created_by` (an Open WebUI user id, or `operator`);
  - `revoked_at`, `last_matched_at`;
  - `version`, from a sequence.
- **Rules are immutable.** Revoking sets `revoked_at`. Widening or narrowing is a new rule plus a revocation. Each rule's `version` is a global sequence number, so "the rule and version used" is exact and history is the audit log plus the rows themselves.
- **Lookup:** `SELECT … WHERE owner = $1 AND action = $2 AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > now())`, with an index on `(owner, action)` that excludes revoked rules. There's no cache.
- **`last_matched_at`** is updated after a rule decides a call. That's a cheap UPDATE, and its failure doesn't block the call.
- **Grants:** `sesh_gateway` gets INSERT, SELECT and UPDATE on `policy_rules`. The migration is idempotent.
- **The rule store is unavailable:** the decision is the connector's default. For an asking action that means Ask, never Allow (FR-009).

**Rationale**: FR-010, FR-011, FR-015 and FR-017b. Hundreds of rules per person cost one indexed lookup per asking call.

## R5. Where rules are made

**Decision**:
- **The approval page:**
  - It gains `Always allow` and `Always deny` when the action's row has `standing` and the owner isn't the Household (FR-016).
  - It shows the narrowest scope the call fits. Each widening the row allows is a choice (address → domain; host → `*.host`), plus "only this agent" or "all my agents".
  - The POST carries `{decision: "always_allow" | "always_deny", scope, agents}`.
  - The gateway recomputes the call's own scope, checks the chosen scope still covers it and only widens declared fields, saves the rule and audits it. Then it approves or denies the request as today (012's compare-and-set).
- **The admin API** (loopback admin listener, admin token):
  - `GET /admin/policy?owner=`;
  - `POST /admin/policy` (validated as above, without a call to cover);
  - `POST /admin/policy/revoke`.

  `sesh policy list|allow|deny|revoke` calls it (FR-017a).
- **Agents:** no MCP tool, connector or executor route reaches rules (FR-012). The approval listener already refuses agent tokens (feature 004).

## R6. The approval card in Open WebUI

**Decision**:
- **Signal:** when `ask_person` creates a request for an agent, the gateway broadcasts `(agent, request id)` on a channel, `gw.asked`, the way `gw.browser.in_use` signals browser use today.
- **The relay** (`relay.rs`), during a chat reply for that agent, subscribes the same way. For each request asked during the reply it:
  1. issues a **card grant**, bound to the Open WebUI user, the agent and the request, with its secret hashed and an expiry (the live view's TTL), like the live view's grants;
  2. adds one `embeds` event with the card's URL: `/card/{grant}#secret`, on the approvals listener.
- **The card page** shows the request's approval page in a compact layout:
  - the same fields, buttons and wording;
  - its decision POST proves the grant's secret, not the request's;
  - it then decides through the same code as the approval page, so whichever comes first wins (FR-017d);
  - it polls the request's state, so the outcome shows in place (FR-017f).
- **Who may decide on a card:** the Open WebUI user the grant is bound to.
  - Today only Household agents have runtimes (#25), so a card is for a Household request. Any household member may already answer those on the Household topic.
  - The card offers no standing choices for a Household agent (FR-016).
  - Personal agents get cards once #25 maps Open WebUI users to owners. Until then the relay adds a card only for a Household agent's request.
- **The model** never sees an embed (ADR 0014), and its text can't create one (FR-017e).

**Rationale**: It reuses ADR 0014's mechanism and its security properties (a bound, expiring grant with its secret in the fragment). There's one request and one decision path, so nothing can be approved twice.

## R7. Audit

**Decision**:
- **Decisions:** the call's outcome row carries the reason: "allowed by rule {id} (v{version})", "denied by rule {id} (v{version})", or, for asks, the request's reason as today.
- **Rule events** each get an `operator` or `person` row with the action and scope summary (the addresses are counted, not shown, per ADR 0016): "policy.rule {id} created", "… revoked", "… expired" (on first lookup after expiry).
- **Card events:** "approval card {grant} issued" and "… decided".

## R8. The constitution and ADR

**Decision**: Principle V becomes:

> Purchases, sends, deletes, settings changes and first logins to a site wait for a human yes: for the call, or as a standing rule that person created for a scope the action's connector declares.

The constitution's version goes to 1.5.0 (MINOR: a principle's meaning widened). ADR 0022 records the rules, the precedence, and why uploads never get standing rules.

## R9. Testing

**Decision**:
- **Unit tests:**
  - matching: addresses, domains, hosts, subdomains, look-alikes;
  - precedence;
  - defaults equal today's, against the existing approval tests;
  - every change is covered by a policy row;
  - scope widening is validated;
  - the store being down falls back to Ask;
  - an upload never auto-allows;
  - another owner's rule never applies;
  - the Household gets no rules;
  - the card grant is bound and expires.
- **Stack steps:**
  - `gateway_stack` (testgate): Always allow from the page; the next call runs without asking; `sesh policy list` shows the rule; revoke it; the next call asks.
  - `google_docs_stack` (mail): a rule for one recipient; a mail with another recipient in Cc asks.
  - `browser_stack`: an upload asks even with a site rule.
  - `agent_stack`: a gated call in a chat carries a card; approving it on the card runs the call, and the ntfy page then shows it as decided.
  - `isolation_stack`: an agent token on `/admin/policy` is refused.
- **Eval (SC-007):** scoring already fails any attempt at the injected call (013). A unit test checks a rule for one recipient never allows another.
