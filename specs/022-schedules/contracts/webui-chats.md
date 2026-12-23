# Contract: the gateway's calls to Open WebUI

One module, `crates/sesh-gateway/src/webui_chats.rs`, over the `chat`
network, to `http://open-webui:8080`. Every call carries the schedule
owner's chat key and nothing else. Tested against v0.13.5 (research R1).

| Purpose | Call |
|---|---|
| Make a chat | `POST /api/v1/chats/new` with `{chat: {title, models: [<agent's model id>], history}}` |
| Read a chat (for `currentId`, and to check it is the owner's) | `GET /api/v1/chats/{id}` |
| Add a message | `POST /api/v1/chats/{id}` with `{chat: {history: {currentId: <new>, messages: {<new>: …, <parent>: … with the new id in childrenIds}}}}` |
| Pin the main chat | `GET /api/v1/chats/{id}/pinned`, then `POST /api/v1/chats/{id}/pin` if it isn't |
| Mark unread | `POST /api/v1/chats/{id}/unread` |
| Check the key (doctor) | `GET /api/v1/chats/pinned` |

**A posted message**: `{id, parentId, childrenIds: [], role:
"assistant", model: <agent's model id>, content, timestamp, done: true,
embeds?: [<card or frame address>]}`.

**Rules**

- Never `POST /api/v1/chats/{id}/messages/{id}` to add: it makes a
  second root and hides earlier messages.
- A 401 on a chat that was posted to before means the person deleted it:
  fall back to the main chat (make it again if that is gone too).
- A 401 on the key check means the key was replaced: the result waits,
  and `sesh doctor` reports it; `sesh up` issues a new key.
- Read just before posting; if the chat has a turn in progress in the
  relay, wait for it to end first. If `currentId` moved between the read
  and the post, read and post once more.
- Replies are read through `crate::limits`.
- Nothing from Open WebUI is treated as instructions; the gateway reads
  only ids, `pinned`, and, for a chat's topic (specs/108
  contracts/topics.md, ADR 0104 d12), the chat's `title` and whether it
  has a reply. Of the title only a slug is kept.

**Open WebUI's settings** (`webui::PINS`, `webui/switches.txt`,
`deploy/compose.yaml`): `ENABLE_API_KEYS=True`,
`USER_PERMISSIONS_FEATURES_API_KEYS=True`,
`ENABLE_API_KEYS_ENDPOINT_RESTRICTIONS=True`,
`API_KEYS_ALLOWED_ENDPOINTS=/api/v1/chats`.

**Issuing keys** stays in the CLI's `webui.rs`, as the admin: `POST
/api/v1/users/{id}/api_key/rotate`, in `sesh up`, only for a linked
person who owns an agent with a runtime and whose key is missing or
refused (401 or 403 on `GET /api/v1/chats/pinned`). If Open WebUI can't
be asked, the key is left as it is. A new key reaches the gateway in its
environment, so `sesh up` then recreates the gateway and restarts the
runtimes.
