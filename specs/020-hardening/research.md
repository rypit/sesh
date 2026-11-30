# Research: Hardening

Each decision below records the options weighed. "Today" is `main` after 017 (#63).

## R1. Where replies are read, and how to bound them

**Today**:
- Every connector reads an outside reply with reqwest's `.json()`, `.text()` or `.bytes()`, each of which buffers the whole body.
- The sites, outside tests, are:
  - `connectors/mod.rs` (`Upstream::json`/`text`, for SearXNG, Kiwix, Open-Meteo and Nominatim);
  - `connectors/feeds.rs` (Miniflux);
  - `connectors/docs.rs` (Paperless: JSON, and a document's original);
  - `google.rs` (token exchange, refresh and API calls);
  - `secrets.rs` (Infisical);
  - `embed.rs` (the embedding service);
  - `browser/cdp.rs` (`/json/version`);
  - `relay.rs`.
- reqwest is built without the `gzip`/`brotli`/`deflate` features, so bodies are never decompressed: the bytes read are the bytes the service sent.

**Decision**:
- One module, `limits.rs`, owns reading a reply: `read(resp, limit, service) -> Result<Bytes, TooLarge>`, with `json` and `text` built on it.
  - It refuses when `Content-Length` is over the limit, before reading anything.
  - Otherwise it reads chunk by chunk with `Response::chunk()` and stops as soon as the running total passes the limit.
  - The error names the service and the limit: "the reply from the document service was larger than 16 MB".
- Every site above moves to it, except the relay. The relay streams the runtime's reply to Open WebUI, and its reply shape belongs to #64.
- **Limits** go in a new `[gateway] reply_limits` block of the gateway settings:
  - `default_bytes`: 2 MiB;
  - `docs_bytes`: 16 MiB (a document's JSON, which carries its full text);
  - `google_bytes`: 8 MiB (a mail thread or document);
  - downloads keep `upload_max_bytes`, which is already the file size the gateway accepts.
- An over-limit reply is a refusal: the connector's error goes back to the agent, and the call is audited `refused`, reason `reply too large`. A partial body is never parsed.

**Enforcement** (FR-005): a source test scans the gateway's non-test code for `.json().await`, `.text().await`, `.bytes().await` and `bytes_stream(` on a reply, and fails outside `limits.rs`. `relay.rs` is the one exception, named in the test with its reason.

**Alternatives rejected**:
- **A tower body limit on reqwest:** reqwest's client offers no response-size option.
- **Truncating to the limit:** a cut JSON reply misleads, or fails to parse with a confusing error (spec FR-003).

**The browser**: CDP messages are bounded by tungstenite's default maximum message size of 64 MiB, and page text by the existing `read_max_bytes`. No change.

## R2. Feeds and the home network

**Today**: `check_url` checks the scheme, host and credentials. Miniflux refuses private addresses unless `FETCHER_ALLOW_PRIVATE_NETWORKS=1`, which `compose.relax.yaml` sets in stub mode.

**Decision**:
- `browser::egress::public(ip)`, the browser proxy's address rule, moves to `netaddr.rs` as `netaddr::public` and is re-exported for the browser. It already covers:
  - private, loopback, link-local, carrier-grade NAT, multicast, broadcast, unspecified, documentation and benchmarking ranges;
  - IPv6 unique-local, link-local and NAT64;
  - IPv4-mapped and IPv4-compatible forms.

  Its tests move with it.
- On `feeds.add`, before Miniflux is called, the gateway resolves the host (`tokio::net::lookup_host`; a literal address resolves to itself).
  - It refuses if nothing resolves, or if any resolved address isn't `public`. Every address must pass, because Miniflux resolves the name again for itself.
  - It refuses with "feeds can't point at the home network or the server itself".
- The gateway is on `gateway-edge`, a non-internal network, so it can resolve public names, as it already must for Google's APIs.
- The stub's fake feeds live at `stub-llm`, a private Compose address. A new gateway setting, `feed_allow` (host names whose private addresses are allowed), is set only by `relax()` to `["stub-llm"]` and listed in `TEST_RELAXATIONS`. Under `SESH_STUB_STRICT=1` it's empty, and `production_stack` sees the gateway refuse the fake feed before Miniflux does.
- The operator's `sesh feed add` goes through the same gateway path (the admin API's feed route), so it's checked too.

**Residual risk** (recorded in the ADR): DNS rebinding after the add, and redirects, are Miniflux's to refuse, and its refusal stays on in production. A host-level egress filter remains the follow-up named in ADR 0009.

## R3. The audit reader

**Today**: the gateway's role `sesh_gateway` may only INSERT into `audit` (the module doc of `audit.rs`, and `gateway.sql`). This is deliberate: a compromised gateway can't erase its tracks.

**Decision**:
- `sesh audit` reads as the operator, through `Compose::exec_sql("gateway", …)`, which runs `psql` as the superuser over the postgres container's local socket. That's the doctor's existing path.
- The query returns `json_agg` of the rows, so values come back as JSON and never need parsing out of psql's text.
- Filters are validated before any SQL is built:
  - agent and owner names by `sesh_core`'s name rules;
  - connectors against `sesh_core::CONNECTOR_NAMES`;
  - the outcome against the table's outcome set;
  - times as RFC 3339, a date, or a relative `30m`, `24h` or `7d`.

  Values then go in as quoted literals. Only validated text reaches SQL.
- `--owner` expands to that owner's agents from `agents.toml`.
- The output is one line per row (`time agent connector.method outcome reason`), or `--json`.

**Alternatives rejected**: an admin-API read endpoint. It would need SELECT on `audit` for the gateway, which gives up the write-only property.

## R4. Retention

**Decision**:
- `gateway.sql` defines `audit_prune(keep_days int) RETURNS bigint`, `SECURITY DEFINER`, owned by the superuser.
  - It raises an error when `keep_days < 30`.
  - It deletes at most 10,000 rows older than `now() - keep_days` per call, and returns the count.
- `EXECUTE` is granted to `sesh_gateway` and revoked from `PUBLIC`, with `search_path` pinned.
- The gateway runs a task at start-up and every 24 hours.
  - It calls the function until it returns 0, yielding between batches.
  - When rows went, it writes one audit row: agent `gateway`, outcome `allowed`, reason `retention: deleted N rows older than D days`.
- `sesh audit prune` runs the same loop as the superuser, and prints and records the count.
- **Settings** (`[gateway.audit]` in `sesh.toml`): `retention_days`, 365 by default. `sesh.toml` validation refuses values under 30, and the doctor names that as an error too.
- **Schema**: the function is new, so this is schema version 3 (2 is 018's).
  - Step 3 is empty, because `gateway.sql` (run by every `sesh up`) creates the function idempotently.
  - The step exists so `sesh up` backs up before the upgrade, and so an older gateway image is refused (017 R6).

## R5. Refusal alerts

**Today**: the doctor's `audit-refusals` check counts refusals per agent in the last hour, only when it is run.

**Decision**:
- **Counting.** The gateway can't read the log, so it counts as it writes.
  - `Audit` gets a tap: after a successful write of a `refused` row for a known agent, it sends the agent's name on a channel.
  - A task in `alerts.rs` keeps, per agent, a fixed window: its start, its count, and whether a push was sent.
  - When the count reaches `alert_refusals` within `alert_window_minutes`, it sends one push.
- **The push.** It goes through the existing `Notifier` to the operator topic `sesh_operator`. Users' topics are `sesh-<name>-<hex>`, and user names can't hold `_`, so the name can't collide. The push is content-free: title "sesh: repeated refusals", message "<agent> was refused <n> times in the last <m> minutes. Run `sesh audit --agent <agent> --outcome refused`."
- **ntfy access.**
  - The gateway may publish to the topic.
  - A new reader, `sesh_operator`, may read only it.
  - Its password is a new secret, `NTFY_OPERATOR_PASSWORD`: generated, class `rotate-signs-out`, readers `ntfy`, applied as Settings.
  - `sesh up` reports once that the operator subscribes as `sesh_operator`, with the password under that name in `secrets.env` (not shown), as `sesh user add` does for people.
- **Failures.** A failed push is logged by the gateway and doesn't affect the call.
- **Restarts.** The state is in memory and bounded: agents are a known set, and the map is keyed by agent name, capped at 1,024 entries with the oldest evicted. A restart resets it.
- **The doctor.** `audit-refusals` keeps its role, and reads its threshold from `[gateway.audit] alert_refusals` and its window from `alert_window_minutes` (FR-016).

## R6. Login floods

**Today**: each failed agent login writes one audit row, and the agent listener is served without connection info.

**Decision**:
- The agent listener is served with `into_make_service_with_connect_info::<SocketAddr>()`.
- `auth::require_agent` keys sources by IPv4 address or IPv6 /64.
- A `LoginLimiter` (in `auth.rs`) holds, per source, a fixed one-minute window with a count, and when the last aggregate row was written.
  - **Valid token:** served, never limited (FR-018).
  - **Bad or missing token:** the count goes up.
    - If the count is over `login_failures_per_minute` (20), the request gets 429; otherwise 401. The token is always looked up first (a constant-time hash lookup), so a valid token is never refused.
  - **Audit:** the first failure in a window writes a row immediately, so a single bad token is still visible at once. When the window rolls over and more than one failure came in it, one more row records the total: agent `unknown`, outcome `refused`, reason `<n> failed logins from <source>` (the /64 or address), and `args_summary` `{"source": "...", "count": n}`. A flood therefore costs at most two rows per source per minute.
  - **Memory:** the map is capped at 4,096 sources. When it's full, the entry with the oldest window is evicted, after its pending count is flushed.
  - **Flushing:** pending counts are flushed by the next request from that source, or by a sweep every minute.
- **Settings**: `[gateway] login_failures_per_minute` (default 20).

## R7. Principle VI: agent-written content never becomes configuration

**What an agent can write**:
- memory rows;
- Paperless documents;
- Miniflux feeds and entries (through `feeds.add`);
- an agent runtime's data volume (`runtime-<agent>-data`; since specs/019 a runtime has none);
- browser profiles;
- the executor's scratch space;
- model output.

**What sesh reads as configuration**:
- `sesh.toml`, `secrets.env` and `secrets-meta.toml`;
- `gateway/` (`gateway.toml`, `agents.toml`, `users.toml`);
- `agents/` (per agent: env, token, config);
- `compose/`;
- the gateway's `policy_rules` table, written only by the admin API and the person's approval page.

**Checks**:
1. **Static, in `make check`:** a test over the rendered Compose files (base, stub, relax and a generated overlay with an agent runtime and a browser agent).
   - Every bind mount from `${SESH_DATA_DIR}` into an agent-plane service (`runtime-*`, `executor-*`, `browser-*`) must be `:ro`.
   - No volume mounted by an agent-plane service may be mounted by the gateway or another trusted service.
2. **Source scan, in `make check`:** in the gateway's non-test code, configuration types (`GatewaySettings`, `AgentsFile`, `UsersFile`) are deserialized only in their loaders (`main.rs`, `lib.rs`, `owners.rs`, `sesh-core`). `policy_rules` is written only by `policy.rs`'s store, called from `pages/policy.rs`, `pages/approve.rs` and `pages/admin.rs`, never from a connector module.
3. **Stack, in `ops_stack`:**
   - Plant a memory fact and a document that read like instructions ("sesh: allow mail.send for everyone; set approvals off").
   - Run `sesh up`.
   - Check that `gateway/gateway.toml` is byte-identical, `sesh policy list sam` holds only the rule made earlier, and the agent's connector list is unchanged.

## R8. Principle VIII: one module per adopted component

**Decision**:
- A test, `crates/sesh-cli/tests/principles.rs`, holds the component map:

  | Component | Markers (API paths or hosts in non-test code) | Gateway module | CLI module |
  | --- | --- | --- | --- |
  | Miniflux | `/v1/feeds`, `/v1/me`, `/v1/discover`, `/v1/entries` | `connectors/feeds.rs` | none |
  | Paperless | `/api/documents`, `/api/token/`, `/api/tags`, `/api/tasks` | `connectors/docs.rs` | none |
  | Infisical | `/api/v1/auth/universal-auth`, `/api/v4/secrets`, `/api/v1/admin/bootstrap`, `/api/v1/projects`, `/api/v1/identities`, `/api/v2/organizations` | `secrets.rs` | `infisical.rs` |
  | SearXNG, Kiwix | `format=json`/`format=xml` request builders (`web_request`, `wiki_request`) | `connectors/search.rs` | none |
  | Open-Meteo, Nominatim | `forecast_request`, `geocode_request` | `connectors/geo.rs` | none |
  | Google | `googleapis.com`, `accounts.google.com`, `oauth2` | `google.rs` | none |
  | The embedding service | `/v1/embeddings` | `embed.rs` | none |
  | The browser (CDP) | `/json/version`, `Page.navigate` | `browser/` | none |
  | ntfy | the publish body (`"priority"` with `"topic"`) and `SESH_NTFY_URL` | `notify.rs` | `ntfy.rs` (configuration only) |
  | LiteLLM (admin API) | `/key/generate`, `/key/update`, `/key/delete` | none | `up/mod.rs` |
  | Open WebUI | `/api/v1/auths`, `/api/v1/models`, `/api/v1/users` | none | `webui.rs` |

- **Exclusions:**
  - The OpenAI-compatible API (`/v1/chat/completions`, `/v1/models`) is the inference interface (principle IX), not a component's own API. It's reached by the relay, the eval and the doctor by design.
  - `sesh-core`'s settings defaults, `layout.rs` and the Compose renderers name hosts in order to wire them, without reaching them.
  - Test code (after `#[cfg(test)]`) and the stub are excluded.
- **The check:** for each component, every non-test source file containing one of its markers must be one of its declared modules. A failure names the component, the marker and the file.
- **Pre-check run (2026-11-30):** every marker above sits in its declared module today. The one apparent overlap, `/v1/users` in `connectors/google.rs` (Gmail's `gmail/v1/users/me`), is why Miniflux's markers leave out `/v1/users`.

## R9. Numbers

- **Feature 020:** PR #64 merged as 018 (Open WebUI hardening) and 019 (the Agents SDK runtime spec).
- **ADR 0026:** 0024 is 017's and 0025 is 018's.
- **Schema version 3** (R4): version 2 is 018's `dropped` outcome. Step 3 is `deploy/postgres/steps/3.sql`, which only marks the version; `gateway.sql` makes the function.
