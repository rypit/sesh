# 0026. Hardening: reply limits, the feed check, the audit reader, retention, alerts, the login limit and two principle checks

- **Status**: Accepted
- **Date**: 2026-11-30
- **Feature**: specs/020-hardening
- **Supersedes / Amends**: amends ADR 0009 (the feed check is now the gateway's too), and ADR 0020 (the audit log gains a retention path). The constitution is unchanged: principles VI and VIII gain checks, and no principle changes
- **Amended by**: ADR 0071 (the host egress follow-up: Miniflux, SearXNG, ntfy and the router go out only through a proxy or forwarder)

## Context

Five items from the outside review (#17) were still open:
- **Unbounded replies.** Connectors read outside replies of any size, so one large reply could exhaust the gateway.
- **Feeds.** The feeds connector relied on Miniflux's own default to keep agents off the home network.
- **The audit log** had no reader, no retention and no alerting.
- **Login floods.** Every failed agent login wrote its own row.
- **Two principles had no check:** VI (agent content never becomes trusted) and VIII (one module per adopted component).

## Decision

1. **Reply limits.** One gateway module, `limits.rs`, reads every connector's reply under a limit: 2 MiB by default, 16 MiB for Paperless, 8 MiB for Google, and the upload limit for a file download.
   - A reply announcing a larger size is refused unread. One that passes the limit while being read is refused at that point.
   - Refusals are audited (`reply too large`). Nothing is cut short.
   - A source test keeps every read going through the module. The chat relay, which streams, is the named exception, and belongs to the Open WebUI work.
2. **The feed check.** Before a feed is handed to Miniflux, the gateway resolves its host and refuses it unless every address is public. The rule is the browser proxy's, now shared from `netaddr.rs`. Stub mode's fake feeds use a listed testing relaxation, `feed_allow`. Miniflux's own refusal stays on in production as the second layer.
3. **The audit reader runs as the operator.** The gateway keeps its INSERT-only hold on the audit log, so a compromised gateway still can't hide its tracks. `sesh audit` queries as the database superuser over the container's local socket, with every filter value checked first.
4. **Retention.** Retention goes through one `SECURITY DEFINER` function, `audit_prune(keep_days)`, that refuses an age under 30 days and deletes in batches. The gateway may only execute it, daily. `sesh audit prune` runs the same function. Each prune that deletes rows is itself recorded.
5. **Alerts.** The gateway counts refusals as it writes them (it can't read the log). When an agent reaches the threshold within the window (10 in 60 minutes by default), it sends one content-free push per agent per window to the operator's own ntfy topic, `sesh_operator`. That topic has its own reader and password.
6. **The login limit.** Failed agent logins are limited per source (IPv4 address, IPv6 /64): 429 after 20 a minute. A valid token is always served. Each source writes at most two rows a minute: its first failure, then the window's total.
7. **Principle checks.** A test over the sources and the rendered Compose files checks two things:
   - each adopted component's own API appears only in its declared module;
   - every mount into an agent-plane container is read-only, no volume is shared between the agent plane and the trusted plane, and configuration is deserialized only by its loaders.

   A stack step plants instruction-shaped content in memory and documents, and checks that nothing in the configuration changes.

## Consequences

- One hostile or broken service can no longer stop every person's agents with one reply.
- The feed check holds even if Miniflux's setting is changed.
- **Residual risks:** DNS rebinding after the add, and redirects, are still Miniflux's to refuse. A host-level egress filter remains a follow-up (ADR 0009).
- The operator can read the log and is told about likely injection attempts, without the gateway gaining any read access.
- Logs older than the retention age are gone. A backup (ADR 0024) keeps older ones if needed.
- A flood can no longer grow the log faster than two rows per source per minute.
- A change that breaks principle VI or VIII now fails `make check`.

## Options considered

- **An admin-API reader for the audit log:** it needs SELECT on `audit` for the gateway, giving up the write-only property.
- **A gateway DELETE grant for retention:** it would let a compromised gateway erase recent rows. The function's 30-day floor prevents that.
- **Truncating oversized replies:** a cut reply misleads, or fails to parse in confusing ways.
- **Alerts to each person's topic:** a person can't read the audit log or investigate. The operator can.
- **A per-token login limit:** a flood uses random tokens, so only the source can be limited.
