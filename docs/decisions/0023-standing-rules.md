# 0023. Connectors declare their policy; a person's standing rules decide calls that would ask

- **Status**: Accepted
- **Date**: 2026-11-30
- **Feature**: specs/015-policy-core
- **Supersedes / Amends**: constitution principle V (2.1.0); ADR 0018's approval page gains standing choices
- **Amended by**: ADR 0043 (decision 29: the address (recipient) scope existed for mail and is not rebuilt)

## Context

Every gated call asks the person, every time. That's tiring for a person who mails the same address weekly or submits forms on the same site, and it trains them to approve without reading. #55 agreed a design: each connector declares, per action, a scope and a default, and the person can say "always" for a scope they choose.

## Decision

1. **Connectors declare policy rows.** Each change method is in exactly one row (`Connector::policies()`), with:
   - its scope fields: an address, a host, or an exact string, read from the call by the gateway;
   - a default (allow, ask, or ask per call), which equals today's behaviour;
   - whether standing rules are offered.

   A test fails for a change with no row, and for a default that differs from today's.
2. **One decision point.** Only a call that would ask today reaches the rules, after the earlier-request lookup and the pre-check. Precedence:
   - a matching deny refuses;
   - a matching allow on a standing row runs the call, audited as "allowed by rule {id} (v{n})";
   - otherwise the call asks.

   When rules can't be read, the call asks.
3. **Rules are the person's.**
   - They are made on their approval page or card (Always allow, Always deny), starting at the narrowest scope and widening only declared fields (an address to its domain, a host to its subdomains, one agent to all the owner's agents).
   - Or the operator makes them through the admin API (`sesh policy`).
   - Rules are immutable and versioned, and revoking is a timestamp. A rule applies only to its owner's agents.
   - No agent can reach them.
4. **Uploads never take a standing rule:** a file leaving the house is asked about every time.
5. **The approval card.** A request asked during a chat reply is added to that reply as a card, bound to the owner's Open WebUI account and the request. It decides through the same code as the page, so the first decision wins.

## Consequences

- A person can stop being asked about what they trust, narrowly, and can see and revoke it.
- An injected recipient or site is never let through by a rule for another: every address in the call must match.
- One indexed lookup per asking call; reads are untouched.
- Approvals that wait for the decision, and MCP elicitation, are a separate feature (#60).

## Options considered

- **Rules in agent memory or skills:** agent-written content is never configuration (constitution VI).
- **A Rego/Cedar engine:** more than three kinds of match need; a person must predict a rule from the page's wording.
- **Always allow from the ntfy notification:** a push can't show the whole call, the scope choices or the secrets' absence.
