# 0022. Every agent is one person's; the chat relay checks the owner; there is no Household

- **Status**: Accepted
- **Date**: 2026-11-29
- **Feature**: specs/016-personal-agents
- **Supersedes / Amends**:
  - ADR 0008's "an owner is a user, or the Household" and its shared topic;
  - ADR 0014's chat relay, which now checks the owner;
  - constitution 2.0.0, which amends the Assistant mode and principle IV.
- **Amended by**: ADR 0031 (an agent's name is split into an id and a display name)

## Context

**Two kinds of owner.** sesh had users and a built-in Household. The Household owned:
- agents;
- shared memories, documents and feeds;
- a Google account;
- a shared approval topic, which every user and a shared `person` ntfy account read.

**Only Household agents could chat,** because the chat relay couldn't tell which person was typing (#25). Anyone signed in to Open WebUI could drive a Household agent, and anyone on the shared topic could approve what it did. No single person was accountable for its actions. Standing rules (specs/015) need exactly one person to speak for each agent.

## Decision

1. **The chat relay checks the owner.**
   - Each user may be linked to an Open WebUI account by email.
   - `sesh up` resolves the email to the account id and writes it to `users.toml`, which the gateway already reloads.
   - The relay forwards a chat only when Open WebUI's signed user header maps to the agent's owner. Anything else gets 403 and one content-free audit row, and nothing reaches the runtime. The Open WebUI admin is no one's owner.
2. **Open WebUI's model access grants mirror ownership.**
   - `sesh up` turns off the admin and model bypasses.
   - Each agent is granted to its owner's account, and `agent-main` to everyone.
   - The grants are a convenience. The relay is the boundary.
3. **There is no Household.** Every agent has an owner who is a user, and `--owner` is required. The following go:
   - shared memory, documents and feeds;
   - the Household Google account and site logins;
   - the Household topic and the `person` ntfy account;
   - the reserved name.

   `sesh up` stops on a leftover Household agent, naming the fix. Data from before isn't migrated, since sesh is pre-release.

## Consequences

- **Accountability:** every action has one person who chats, approves and is named in the audit.
- **No sharing:** people can't share documents or memories through sesh. If that comes back, it will be an explicit grant from one person to another, never a shared owner.
- **One kind of owner** in every connector, page, test and fake.
- **Name collisions:** a stack upgraded with old Household data must be reset. Otherwise a new user named `household` would inherit the old `sesh-household` accounts in Paperless and Miniflux.

## Options considered

- **Keep Household agents, with chats open to everyone:** no one is accountable, and standing rules have no one to belong to.
- **Keep the Household as a shared data space only:** writes to it still have no single owner to approve or answer for them.
- **Model visibility alone:** a crafted request names any model, so the check must be in the gateway.
- **The gateway asks Open WebUI for the user:** it would need Open WebUI's admin login and a new route. The CLI already reaches Open WebUI through one module.
