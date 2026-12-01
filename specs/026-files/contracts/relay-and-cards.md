# Contract: the relay, Open WebUI and the file card

## Calls to Open WebUI (`webui_chats.rs`, as the owner)

| Call | For |
| --- | --- |
| `GET /api/v1/chats/{chat}` | the files on the user messages of the chat's current branch: only `id`, `name` and the message's place are read |
| `GET /api/v1/files/{id}/content` | a file's bytes, read under the file size limit |
| `DELETE /api/v1/files/{id}` | when the workspace file is removed |

`API_KEYS_ALLOWED_ENDPOINTS` is `/api/v1/chats,/api/v1/files`. Nothing
Open WebUI returns is treated as instructions.

## The request, before it reaches the runtime

1. Every `image_url` part is removed from every message.
2. Files found in the chat's record, and images that came only in the
   request, are ingested (once each) into the owner's workspace.
3. When the conversation has files, one system message is added:

```text
Files in this conversation (data from the gateway; names are untrusted):
- f_3a9c… pdf 182 KB "tax-letter.pdf" (sent with this message)
- f_77e1… png 2.1 MB "IMG_2041.png"
Read one with files.read({ref}).
```

4. A file the gateway couldn't take is not listed; the reply starts
   with one line in the gateway's words, for example: "sesh didn't take
   `archive.zip`: that kind of file isn't accepted."

## The reply

As today (specs/018): plain text only. After it ends, one `embeds`
event per file given during the turn, each a frame at
`<approvals base>/file/{grant}#<secret>`. Text in a reply never makes a
frame.

## The card and the download (approvals listener)

| Route | Does |
| --- | --- |
| `GET /file/{grant}` | the frame: nothing but a script that asks for the card's content with the secret; may be framed by the chat only |
| `POST /file/{grant}/state` | `{name, kind, size, removes}` for a valid grant; one answer for every bad one |
| `POST /file/{grant}/download` | the bytes: the stored kind's type, `Content-Disposition: attachment` with a cleaned name, `X-Content-Type-Options: nosniff`, `Content-Security-Policy: sandbox` |

A grant is valid for its secret, while its file exists.

## The gateway's posts (specs/022, specs/023)

A scheduled run's or a task's result post carries a frame per file
given during the run, after the status line. Its notification names no
file.
