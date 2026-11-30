# Research: Open WebUI hardening

All findings are from the Open WebUI v0.13.5 Python package (the version
sesh pins, `ghcr.io/open-webui/open-webui:v0.13.5`) and the frontend
source maps shipped in it, read on 2026-11-30. Paths are inside the
package (`open_webui/…`) or the frontend sources (`src/lib/…`).

## R1. What Open WebUI acts on in an upstream reply

**Finding.** While it streams from an OpenAI-compatible connection,
Open WebUI reads each `data:` chunk and acts on far more than `event`
(`utils/middleware.py`, the streaming handler):

| Field in a chunk | What Open WebUI does |
|---|---|
| `event` | Passed to its event emitter: `status`, `message`, `replace`, `embeds`, `files`, `source`/`citation`, `notification`, and the rest |
| `selected_model_id` | Switches the chat's model and saves it on the message |
| `type: "response.*"` items | Responses-API output items, including `annotations` shown as sources |
| `choices[].delta.annotations` | `url_citation` annotations become sources |
| `choices[].delta.tool_calls` | Collected and **run with Open WebUI's own tools** for that request (`execute_tool_call`) |
| `choices[].delta.images` | Saved as files on the message (`get_image_urls`, then `chat:message:files`) |
| `choices[].delta.content`, `reasoning_content` / `reasoning` / `thinking` | Shown as text and reasoning |
| `usage`, `timings`, `error` | Usage display; an error message |

Events that wait for a person (`confirmation`, `input`,
`request:elicitation`) go through `event_call`, which only in-process
tools reach. An upstream stream only reaches `event_emitter`.

**Decision.** The relay keeps an **allowlist**, not a blocklist. Each
JSON `data:` chunk is rebuilt from scratch as
`{id, object, created, model, choices: [{index, delta: {role?, content?,
reasoning_content?}, finish_reason}], usage?}`. `content` and reasoning
are kept only as strings; `error` only as `{message: <string>}`. Every
other field and every chunk without `choices` (Responses-API items, bare
events) is dropped. `data: [DONE]` and SSE comment lines pass;
`event:`/`id:`/`retry:` field lines are dropped. Non-streamed replies are
rebuilt the same way, with `message` in place of `delta` (spec FR-005).
The gateway's own live-window event is added after this step, so it is
the only event that can reach Open WebUI.

**Rationale.** A blocklist would miss the next field Open WebUI starts
reading. The plain fields above are everything a chat reply needs.

**Alternatives.** Drop only `event` (the spec's first wording): leaves
tool calls, model switches and images. Rejected.

## R2. Open WebUI's tools in requests to an agent

**Finding.** When its built-in tools are on for a model, Open WebUI adds
them to the request it sends the connection (native function calling),
and runs any tool call that comes back (R1). The built-in tools include
`create_skill`, `update_skill_files`, `create_automation`, notes, memory,
web search and more (`tools/builtin.py`; categories in `utils/tools.py`).

**Decision.** Two guards, either of which is enough on its own:

1. The relay removes `tools`, `tool_choice`, `functions`,
   `function_call` and `parallel_tool_calls` from the request body before
   it reaches the runtime (spec FR-006b). A body that isn't a JSON object
   is refused with 400, without reaching the runtime.
2. Tool calls never come back (R1), so Open WebUI has nothing to run.

`sesh up` also turns built-in tools off on every model entry it makes
(R4), which covers `agent-main`, a plain model with no relay.

## R3. The switches, and their values in v0.13.5

**Finding.**
- `ENABLE_PLUGINS` (env only, default true) is a master switch:
  `ENABLE_TOOLS`, `ENABLE_FUNCTIONS` and `ENABLE_TOOL_SERVERS` are each
  `ENABLE_PLUGINS and …` (`env.py`). Machines follow tool servers
  (`'enable_machines': ENABLE_TOOL_SERVERS`, `main.py`). Being env-only,
  none can be turned back on from the admin settings.
- **Terminals, machines and Tether have no switch of their own.**
  Machines and Open Terminal servers are admin-added connections
  (`MACHINE_CONNECTIONS`, alias `TERMINAL_SERVER_CONNECTIONS`, default
  `[]`). Tether's tools and terminals need tool servers (changelog). Tether
  models stay available to their own person (spec Assumptions).
- Defaults that matter: `ENABLE_CODE_EXECUTION` true,
  `ENABLE_CODE_INTERPRETER` true, `ENABLE_AUTOMATIONS` true,
  `ENABLE_COMMUNITY_SHARING` **true** (shares chats to an outside site),
  `ENABLE_CHANNELS` false, `ENABLE_APPS` false,
  `USER_PERMISSIONS_WORKSPACE_TOOLS_ACCESS` false.
- `ENABLE_PERSISTENT_CONFIG=False` (already set by sesh) makes the
  environment win over stored settings at start. The admin settings can
  still change a value until the next restart, which is why the doctor
  reads the **running** configuration (R6).

**Decision.** The pinned set, in one table in `crates/sesh-cli/src/webui.rs`
(`PINS`, data-model.md), each with its value, reason and principle:
`ENABLE_PLUGINS`, `ENABLE_TOOLS`, `ENABLE_FUNCTIONS`, `ENABLE_TOOL_SERVERS`
= false; `TOOL_SERVER_CONNECTIONS`, `MACHINE_CONNECTIONS` = `[]`;
`ENABLE_CODE_EXECUTION`, `ENABLE_CODE_INTERPRETER`, `ENABLE_CHANNELS`,
`ENABLE_AUTOMATIONS`, `ENABLE_AUTOMATION_WEBHOOKS`, `ENABLE_APPS`,
`ENABLE_USER_WEBHOOKS` (chat events to any address),
`ENABLE_COMMUNITY_SHARING` = false; and the user permissions
`USER_PERMISSIONS_WORKSPACE_TOOLS_ACCESS`,
`USER_PERMISSIONS_WORKSPACE_SKILLS_ALLOW_SHARING`,
`USER_PERMISSIONS_WORKSPACE_SKILLS_ALLOW_PUBLIC_SHARING` = false.
`deploy/compose.yaml` lists them; a unit test checks it against the
table, as the network layout's tests do. A reference copy of the
switches read in v0.13.5 sits beside it (`webui/switches.txt`), as
the previous runtime's toolset list did (specs/009).

**Alternatives.** Write them only in the generated overlay: the overlay
is only written when an agent has a runtime, and `agent-main` alone
needs them too. Rejected.

## R4. Built-in tools on sesh's model entries

**Finding.** Built-in tools are used only when
`meta.capabilities.builtin_tools` is true (default) **or** the chat is a
note's chat (`use_builtin_tools`, `utils/middleware.py`). Per category,
`meta.builtinTools.<category>` (default true) decides. The categories in
v0.13.5: automations, calendar, channels, chats, code_interpreter, files,
image_generation, knowledge, memory, notes, notifications, skills,
subagents, tasks, time, tools, user_input, users, video_generation,
visualizations, web_search. With built-in tools off, a person's skills
are put into the prompt as text instead of offered through `view_skill`
(the skills block, `utils/middleware.py`), so skills keep working.

The model entries `sesh up` already writes (`/api/v1/models/model/access/update`,
specs/016) are created with empty `meta`.

**Decision.** `sesh up` writes each entry's `meta` with
`capabilities.builtin_tools: false` and every category in
`builtinTools` false (the note-chat case ignores the first), through
`/api/v1/models/model/update`, keeping the entry's grants. One function
in `webui.rs`, tested against `FakeHttp`.

## R5. Images, media and frames in a reply

**Finding.**
- Markdown images: `MarkdownInlineTokens.svelte` renders
  `<Image src={token.href} allowExternal={true}>`, and `Image.svelte`
  sets `<img src>` directly: no proxy. The browser fetches it on render.
- Raw HTML in a reply (`HTMLToken.svelte`, sanitised by DOMPurify) also
  renders `<video>` and `<audio>` with any `src`, any `<iframe src>`
  (sandboxed, but still fetched), and YouTube embeds.
- Open WebUI sets a `Content-Security-Policy` header from its
  `CONTENT_SECURITY_POLICY` environment variable on every response
  (`utils/security_headers.py`).
- The gateway's live window is an iframe at `approvals_base_url`
  (`browser/live.rs`), whose page sends no `frame-ancestors`.

**Decision.** A content-security policy on Open WebUI, with only the
directives that matter, so Open WebUI's own scripts and styles are
untouched:

```
img-src 'self' data: blob:; media-src 'self' data: blob:;
frame-src 'self' <approvals origin>; object-src 'none'
```

`<approvals origin>` is the scheme, host and port of the gateway's
`approvals_base_url`. Because it depends on the install, `sesh up`
computes it and passes it to Compose as `SESH_WEBUI_CSP`, which
`deploy/compose.yaml` sets as Open WebUI's `CONTENT_SECURITY_POLICY`
(required: Compose refuses to start without it). It covers `agent-main`
too, which no relay sees.

**Rationale.** The browser enforces it whatever the markup, encoding or
chunking, for every model.

**Alternatives.**
- Rewrite image markdown in the relay: misses `agent-main`, raw HTML,
  reference-style links, and tokens split across chunks. Rejected.
- `default-src 'self'`: would need Open WebUI's inline scripts listed,
  and break on its upgrades. Rejected.

**Consequences.** YouTube embeds and outside images in replies don't
show. Links still work, on a click.

## R6. The doctor check

**Decision.** A new check, `webui-features`
(`crates/sesh-cli/src/doctor/webui.rs`), signed in as the admin as
`webui-links` is. It reads:

- `GET /api/config`: each pinned feature flag;
- `GET /api/v1/configs/tool_servers` and `GET /api/v1/configs/machines`:
  both empty;
- `GET /api/v1/tools/`: no rows. (Functions aren't listed: their list is
  always empty while Functions are off, which `/api/config` reports.)
- each sesh model entry (`GET /api/v1/models/model?id=…`): built-in tools
  off;
- `GET /api/v1/users/default/permissions`: Tools access and skill
  sharing off. The admin can't list other people's skills (with
  `BYPASS_ADMIN_ACCESS_CONTROL=False`, as sesh runs it), so the check is
  that nobody may share one, not that none is shared;
- `GET /`: the `Content-Security-Policy` header equals what `sesh up`
  wrote.

Anything it can't read, or a flag missing from `/api/config`, is a
failure that names it (spec FR-008).

## R7. Tests

- **Unit (sesh-gateway):** the reply reducer, table-driven, one row per
  field in R1, streamed and not, with events split across chunks; the
  request stripper; a hermetic relay test with a fake upstream (an axum
  server in the test) emitting every kind, checking the bytes Open WebUI
  would get and the audit rows.
- **Unit (sesh-cli):** `PINS` against `deploy/compose.yaml`; the
  reference list against `PINS`; the policy for a few
  `approvals_base_url` values; `webui-features` against fixed readings, one
  failing case per pin, connection, Tool, sharing permission, model
  entry and policy; the model-entry update.
- **Stack (`agent_stack`, extended):** after `sesh up`, `webui-features`
  passes and Open WebUI serves the policy; turning channels on through
  the admin API makes it fail, naming `ENABLE_CHANNELS`, and turning it
  back off passes again; a chat through the relay with Open WebUI's
  tools in the request reaches the stub with none.
- **The browser itself** enforcing the policy is checked once by hand
  (quickstart.md, step 5) rather than in CI: the stack tests have no
  browser pointed at Open WebUI, and the policy is a web standard.
