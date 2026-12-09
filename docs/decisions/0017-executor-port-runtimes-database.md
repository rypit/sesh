# 0017. The executor port binds per network; personal runtimes wait for an owner check; one module reaches Postgres

- **Status**: Accepted
- **Date**: 2026-11-28
- **Supersedes / Amends**: ADR 0004 (where the executor port binds); ADR 0012 (which agents may have a runtime); ADR 0014 (the chat relay's known gap)

## Context

The cleanup audit (issue #25) found three gaps at the gateway's
boundary.

- **The executor port.** The gateway bound `:7001` on `0.0.0.0`, so
- **Amended by**: ADR 0043 (decisions 9, 17: Postgres is a core seam reached through a pool, and a feature gets only an owner-bound transaction the kernel opens, never a `Db` of its own); ADR 0044 (decision 4: the executor port is bound only on a granted agent's network, and nowhere when no agent is granted scripts)
  every network it is on reached it: Open WebUI on `chat`, Infisical,
  ntfy, Postgres, the embedding service, each agent runtime and each
  browser. A call still needs a per-run capability and must come from
  the agent's own executor, so nothing could act, but the port was far
  wider than its purpose. A layout test even recorded a browser reaching
  it.
- **The chat relay.** It checks that a chat comes from Open WebUI (the
  signed user header) but not which person it is. Any Open WebUI user
  can chat with any agent that has a runtime, and is handed that agent's
  live browser view. Only Household agents have had runtimes, so nothing
  leaks today; a personal agent with a runtime would leak.
- **Postgres.** The audit log, approvals and memory each opened their
  own connection with their own reconnect logic, against "each adopted
  component is reached through exactly one module".

## Decision

- **`:7001` binds only on each `exec-<agent>` network.** `sesh up` gives
  the gateway an alias on each (`gateway-exec-<agent>`) and lists them as
  `executor_listen` in `gateway.toml`; the gateway binds each alias's
  address and nothing else, as `:7000` already does on `agent-<agent>`.
  Executors call that alias. Without `executor_listen` (the eval stack's
  own gateway, alone on its executor's network), the old
  `SESH_EXECUTOR_LISTEN` default stays. The layout table, the doctor's
  network check and the stack tests follow the new rule.
- **Only Household agents get a runtime until 012.** `sesh agent add`
  refuses `--runtime` for a personal agent, and `sesh up` refuses an
  `agents.toml` that has one. 012 adds the owner check to the relay
  (mapping Open WebUI users to sesh users) and lifts the guard.
- **`crates/sesh-gateway/src/db.rs` is the one module that connects to
  Postgres.** The audit log, approvals and memory each hold a `Db` and
  run their own SQL through it; it connects lazily and drops a closed
  connection so the next call reconnects.
- **A document's bytes recheck the owner.** `docs::document_bytes` no
  longer trusts the reference's issuer: it checks the document's owner
  against what the reference's owner may read.

## Alternatives

- **Keep `:7001` open and rely on the capability and peer checks.**
  Defence in depth is the point; the port has one purpose.
- **Add the relay's owner check now.** It needs a mapping from Open
  WebUI users to sesh users, which is 012's work; the guard closes the
  gap until then.
- **Record the three Postgres modules as an exception.** The shared
  module is small, and it also unifies three copies of the reconnect
  logic.

## Consequences

- Only executors reach the executor port; `isolation_stack`,
  `network_stack` and `agent_stack` check it from every service.
- A household can't give a personal agent a runtime until 012.
- A new store in the gateway uses `db::Db`; nothing else calls
  `tokio_postgres::connect`.
