# 0027. The agent runtime is the Agents SDK in workerd, holding no credential

- **Status**: Accepted
- **Date**: 2026-11-30
- **Feature**: specs/019-agents-sdk-runtime
- **Supersedes / Amends**: supersedes ADR 0012; amends ADR 0002 (languages) and ADR 0015 (where recall runs)
- **Amended by**: ADR 0031 (the call before a turn fetches the owner's profile too); ADR 0043 (decision 6: the runtime no longer fetches memory before a turn; the gateway adds what the before-a-turn hooks return)

## Context

Each agent with a runtime ran an adopted open-source agent (ADR 0012).
It shipped with dozens of built-in tools, a terminal, files and a
browser among them, which sesh had to switch off one by one and then
check stayed off. Its memory hook needed a Python plugin (ADR 0015).
sesh used little else of it.

A spike (`docs/research/agents-sdk-runtime.md`) ran the Cloudflare
Agents SDK under standalone workerd, with no Cloudflare account: state
on local disk, the gateway's tools through its MCP client, the model
router through the AI SDK. The SDK has no built-in tools. The spike also
found that the SDK stores anything passed to its MCP client in plain
text, credentials included.

## Decision

1. **The agent runtime is the Agents SDK in workerd**, one container per
   agent (`runtime-<agent>`, image `sesh-runtime:dev`, built from
   `runtime/`), configured only by `crates/sesh-cli/src/runtime.rs`. The
   household chose it on 2026-11-30.
2. **Three workers, so the agent's code holds no credential:**
   - `ingress` holds the agent's API key and serves the chat endpoint;
   - `agent` (the SDK) holds no secret; its only way out is `egress`;
   - `egress` holds the gateway token and the router key, reaches only
     the gateway's agent port and the model router, and adds each one's
     credential itself.

   Nothing secret is ever given to the SDK, so it can't store one.
3. **Stateless.** Open WebUI sends the whole conversation each turn. The
   SDK's own records live on a tmpfs in a read-only container, and
   nothing outlives a restart. workerd's in-memory storage would be
   simpler, but doesn't support the SQLite the SDK needs.
4. **The gateway's tools and nothing else.** The source may import only
   an allowlist of modules (`scripts/npm-check.py`), and the image build
   refuses a bundle holding any optional SDK module (browser, web
   fetch, web search, skills, harnesses, channels, voice, x402). Three
   build shims replace platform-only imports standalone workerd lacks.
5. **Recall moves into the runtime** (amends ADR 0015), with the same
   gateway call and untrusted block the plugin used.
6. **Elicitation:** URL mode only; no answer from a runtime is a
   person's decision (#60).
7. **The runtime contract** (specs/019 `contracts/runtime.md`) states
   what any runtime must offer and must not do. The tests check the
   contract.
8. **Upgrade.** `sesh up` moves an agent recorded with any other runtime
   to this one, and removes the old runtime's data volume after a
   backup.
9. **The previous runtime is named nowhere** in the repository. Past
   specs and ADRs are reworded in neutral terms, and `make check`
   (`no-old-runtime`) keeps it so.

## Alternatives

- **Keep the previous runtime:** its built-in tools stay a standing risk
  to switch off and check, for little that sesh uses.
- **Credentials in the agent worker, passed to the SDK:** stored in
  plain text by the SDK (the spike). Rejected.
- **A custom fetch in the agent adding headers:** the agent's isolate
  would hold the values. Rejected.
- **A sidecar proxy container:** another image and container for what
  a worker does in-process. Rejected.
- **A real-model comparison with the previous runtime first:** the
  household chose to judge the new runtime in real use (specs/019
  Clarifications).

## Consequences

- **Threat model:** a compromised runtime can call the gateway with its
  own token and the router with its aliases-only key, through code that
  never sees either value; it can reach nothing else, refused inside
  the runtime and absent from the network. It stores nothing that
  outlives a restart. `sesh doctor` and `agent_stack` check that no
  credential is in its storage.
- **sesh owns more code** (about 600 lines of JavaScript in `runtime/`),
  inside the untrusted runtime (ADR 0002), with unit tests that run in
  its image build.
- **Supply chain:** the runtime's npm dependencies go through
  `scripts/npm-check.py`; MIT-0 and CC-BY-4.0 join the licence
  allow-list. The SDK is pre-1.0 and is pinned exactly; each upgrade
  re-runs the bundle guard and the tests.
- **Size:** the runtime shares the executor's base and workerd layers;
  each adds about 3 MB.
- **Not carried over:** the previous runtime's own session records.
  Open WebUI keeps the chat history.
