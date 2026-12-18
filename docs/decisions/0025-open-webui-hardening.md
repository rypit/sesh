# 0025. Open WebUI gets plain replies, and its own ways out are pinned off

- **Status**: Accepted; amended by 0091
- **Date**: 2026-11-30
- **Feature**: specs/018-webui-hardening
- **Supersedes / Amends**: ADR 0012 (Open WebUI's role next to the runtime); ADR 0014 (what the chat relay forwards)

## Context

Open WebUI is to become sesh's primary interface, and the place where
people approve what their agents do (specs/015's approval card). Reading
Open WebUI v0.13.5, the version sesh pins, found three gaps
(specs/018 research.md):

- **The relay passes the runtime's reply unchanged** (ADR 0014). Open
  WebUI acts on much more than its text: any `event` (embeds, files,
  sources, notifications, status, message rewrites), `selected_model_id`
  (switches the chat's model), generated `images`, link `annotations`,
  Responses-API items, and `tool_calls`, which it **runs with its own
  tools**. Open WebUI also adds its built-in tools to requests (writing
  skills and automations, notes, memory and more). An untrusted runtime
  could draw a fake approval, embed any page, or have Open WebUI run a
  tool for it.
- **Open WebUI has its own ways out**, several on by default: Tools and
  Functions (plugin code in its database), tool servers, machines and
  Open Terminal servers, code execution and the code interpreter,
  automations and their webhooks, apps, channels shared between people,
  user webhooks, and community sharing, which sends chats to an outside
  site.
- **A reply loads outside content on render.** Markdown images are shown
  from any address with no proxy, and raw HTML in a reply can load
  `<video>`, `<audio>` and `<iframe>` sources. An injected instruction
  can make the person's browser send private data to an attacker, with
  no click, for agents and for the plain model alike.

## Decision

1. **The relay forwards only a plain reply.** Every reply, streamed or
   not, is rebuilt from an allowlist: id, object, created, model, and per
   choice its index, role, text and reasoning text (as strings), finish
   reason; numeric usage; an error's message. Everything else is
   dropped, and each dropped kind is audited by type and count with no
   content (ADR 0016). The gateway's own events (today the live window)
   are added after this step, so they are the only events Open WebUI can
   receive.
2. **Open WebUI's tools never reach a runtime.** The relay removes
   `tools`, `tool_choice`, `functions`, `function_call` and
   `parallel_tool_calls` from each request, and refuses a body that
   isn't a JSON object. Tool calls can't come back (1).
3. **Open WebUI's ways out are pinned off** in its environment, from one
   table (`webui::PINS`, each with its reason and principle):
   `ENABLE_PLUGINS` (a master switch for Tools, Functions, tool servers
   and machines), empty tool server and machine connection lists, code
   execution, the code interpreter, channels, automations and their
   webhooks, apps, user webhooks, community sharing, users' access to
   Tools, and skill sharing. `ENABLE_PERSISTENT_CONFIG=False` (already
   set) makes the environment win at every start.
4. **No model gets Open WebUI's built-in tools.** `sesh up` writes each
   model entry it makes (each agent, and `agent-main`) with built-in
   tools off, per category too. People's own skills keep working: Open
   WebUI puts them in the prompt as text.
5. **A content-security policy limits what a page loads** to Open WebUI
   itself and the gateway's live window:
   `img-src 'self' data: blob:; media-src 'self' data: blob:;
   frame-src 'self' <approvals origin>; object-src 'none'`. It depends
   on the install's `approvals_base_url`, so `sesh up` passes it to
   Compose.
6. **`sesh doctor` checks the running configuration** (`webui-features`):
   every pin, the connection lists, Tools, the model entries, the sharing
   permissions and the policy. It fails closed.

## Alternatives

- **Drop only `event` from the reply.** Leaves tool calls, model
  switches and images. Rejected.
- **A blocklist of fields.** Misses whatever Open WebUI reads next.
  Rejected.
- **Rewrite image markdown in the relay.** Misses the plain model (no
  relay), raw HTML, reference-style links, and markup split across
  chunks. Rejected for the browser-enforced policy.
- **A full `default-src` policy.** Would have to list Open WebUI's own
  inline scripts and break on upgrades. Rejected; the policy names only
  what a reply could load.
- **Turn off people's skills.** Skills a person writes are their own
  instructions, like typing them; only model-written skills are agent
  content (constitution VI). Rejected; built-in tools are off instead.

## Consequences

- **Threat model:** a compromised runtime can put only text into a
  chat. Open WebUI runs nothing on its behalf, and a reply can't make
  the browser fetch outside content. Links still work, on a click.
- **Not available in Open WebUI:** plugins, tool servers, terminals and
  machines, code execution, automations, channels, community sharing,
  outside images and YouTube embeds in replies. Automations may come
  back as the scheduler (issue #62) through a later decision.
- **Schema 2:** the audit gains a `dropped` outcome (step
  `deploy/postgres/steps/2.sql`, ADR 0024's schema versions), so an older
  sesh refuses a database that holds such rows.
- **Upgrades:** each Open WebUI upgrade re-checks the switches
  (`webui/switches.txt`) and, by hand, that the browser enforces the
  policy (specs/018 quickstart.md).
- **Groups:** Open WebUI's group permissions can grant more than the
  defaults; sesh creates no groups, and the doctor checks the defaults.
