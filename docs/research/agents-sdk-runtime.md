# Cloudflare Agents SDK as the agent runtime: spike findings

Spike run on 2026-11-30 in a Linux container, to see whether the
Cloudflare Agents SDK could replace the previous agent runtime (ADR 0012) as the runtime
each agent runs in. Versions: `agents` 0.33.0, `ai` 7.0.168,
`@ai-sdk/openai-compatible` 3.0.89 and `workerd` 1.20261125.1 (the
executor's pin), bundled with esbuild 0.28.2. No Cloudflare account was
used.

The setup was one standalone `workerd serve` process with:
- an `Agent` subclass in a Durable Object (SQLite on local disk), serving
  `/v1/chat/completions` and `/v1/models`;
- two Node fakes: LiteLLM, which asks for one tool call and then answers
  with its result, and the gateway's MCP endpoint (Streamable HTTP, bearer
  token required, one `memory_recall` tool);
- a canary port the runtime must never reach.

No real model, gateway, Open WebUI or Compose stack was involved. The
spike code is not in this repository.

## Results

| Question | Result |
|---|---|
| Does the SDK run under standalone workerd? | **Yes, with three build-time shims.** The `agents` main entry statically imports `cloudflare:email` (and `mimetext`, whose `mime-types` needs `path`); `ai` bundles Vercel's hosted gateway provider, whose `@vercel/oidc` requires `fs`/`path`/`os`. Standalone workerd provides none of these, so the Worker fails to load. Aliasing all three to stubs that throw fixes it. Nothing sesh uses touches them. |
| MCP client against the gateway | **Works.** `addMcpServer("sesh", url, { transport: { type: "streamable-http" } })` connects, lists tools, and `this.mcp.getAITools()` gives the AI SDK one tool, `tool_sesh_memory_recall` (namespaced `tool_<server id>_<tool>`). |
| Tool call through the model router | **Works.** `generateText`/`streamText` with the OpenAI-compatible provider at `http://litellm:4000/v1`, alias `agent-main`: the model asks for the tool, the SDK calls the gateway, and the second turn answers with the result (2 steps). |
| Tools the model is offered | **Only the gateway's.** The request to LiteLLM carries exactly `tool_sesh_memory_recall`. The SDK has no default tools. |
| OpenAI-compatible SSE out | **Works, written by hand.** The SDK has no OpenAI-compatible server; a ~30-line handler turns `textStream` into `chat.completion.chunk` events and `[DONE]`. Not yet tested through the gateway's chat relay or Open WebUI. |
| Scheduling | **Works, and survives a restart.** `this.schedule(6, "tick", …)` was set, workerd was stopped before it was due and started 8 s later; the alarm fired on start, before any request. |
| State across restarts | **Works.** The SDK's own tables and the agent's table persist in the Durable Object's SQLite; the MCP connection is restored from it. |
| No route out | **Holds, by configuration.** `globalOutbound` is an egress Worker that forwards only the gateway's and LiteLLM's host names to two `external` services and refuses everything else with 403 (that Worker's own outbound is a deny Worker). `fetch` to `127.0.0.1:9999`, `example.com` and `canary:9999` was refused; the canary was never reached. |
| Where credentials live | **Problem, then fixed.** With the bearer token in `addMcpServer`'s `transport.headers`, the SDK **persists it in plain text** in `cf_agents_mcp_servers` (the token was found in the SQLite WAL). Moving both credentials into the egress Worker's bindings, which sets `Authorization` per host, fixes it: the agent's `env` holds only its Durable Object binding, and neither value is on disk. |
| Opt-in tools stay out | **Yes.** The package ships `agents/browser`, `webfetch`, `websearch`, `skills`, `harness/container`, Telegram and Slack channels and more, but only as subpath exports. The bundle's 30 `agents` modules include none of them, only `email.js` and `email-send.js` (pulled in by the main entry, and stubbed). |
| Size | 2.8 MB bundle (zod 0.85 MB, `ai` 0.81 MB, `agents` 0.68 MB, `@modelcontextprotocol/client` 0.62 MB) from 140 installed packages, against the previous runtime's ~1.4 GB image. |

## What this means for sesh

- **One way out holds by construction.** the previous runtime needs every built-in
  toolset switched off, plus checks that it stays off. Here the only tools
  are the ones sesh's code adds. A build-time check on the esbuild
  metafile, refusing any `agents/{browser,webfetch,websearch,skills,harness}`
  module, can replace the resolved-toolsets check in `sesh doctor` and
  `agent_stack`.
- **The egress Worker is a third guard**, on top of the Compose pair
  networks: an allow-list of two host names, inside the runtime's process.
- **It is a stronger credential posture than today's.** the previous runtime reads its
  token and keys from its environment. Here the agent's isolate never holds
  them; only the egress Worker does, in a separate isolate in the same
  process and container. This is a change to where secrets live, so it
  needs a row change in `SECRETS` (ADR 0021) and an ADR.
- **Never pass credentials through the SDK's options.** Anything given to
  `addMcpServer` is persisted. That is worth a negative test: no
  credential in the runtime's data directory.
- **sesh would own more code.** The chat endpoint, the message
  conversion, memory recall before each turn (today's Python
  `sesh_memory` plugin) and the system prompt become sesh's JavaScript,
  inside the untrusted runtime (ADR 0002 allows this).
- **Three shims to maintain.** They are build aliases, re-checked on
  every `agents`/`ai` upgrade. An upstream change could add more
  platform-only imports, and the spike shows that fails loudly at start,
  not quietly at run time.
- **The dependency tree is wider than the executor's.** It falls under
  `scripts/npm-check.py` if it lives in its own package. The lockfile
  has 226 packages (dev and optional peers included). `npm audit` finds
  no advisories. Two licences are not on `deny.toml`'s allow-list:
  `postal-mime` (MIT-0, a direct dependency of `agents`, for email) and
  `caniuse-lite` (CC-BY-4.0, reached through `agents`'s Babel decorators
  plugin, a build tool). Both are permissive, and neither reaches the
  bundle's runtime code, but allowing them is a decision. `agents`
  releases about weekly and is pre-1.0.

## Decision so far (2026-11-30)

The household chose the Agents SDK runtime. **The previous runtime is removed in the
same change that adds the new runtime**, so sesh always has a working
runtime, and every trace goes: code, configuration, tests, the
constitution, the architecture doc and diagram, `AGENTS.md`, and the
past specs and ADRs too. The chat relay already forwards nothing
runtime-specific (specs/018).

## Not yet answered

1. **Real models.** The fake router returned well-formed `tool_calls`.
   Whether the AI SDK path holds up on a local model through LiteLLM, as
   well as the previous runtime's tool-call handling does, needs `sesh eval` (feature
   003) against both runtimes on the reference Mac.
2. **The chat relay and Open WebUI.** The SSE shape is standard, but the
   relay (`crates/sesh-gateway/src/relay.rs`) adds the live browser
   embed mid-stream and, since specs/018, passes only a plain reply.
   This needs a stack test with the real gateway.
3. **Conversation history.** The spike sent the whole history each turn,
   as Open WebUI does. Whether the runtime should keep its own (the SDK's
   `AIChatAgent`/sessions), or stay stateless per request as the previous runtime's API server is used today, is a design choice.
4. **The real gateway's MCP endpoint**, including its session handling
   and errors, as opposed to the fake's stateless JSON responses.
