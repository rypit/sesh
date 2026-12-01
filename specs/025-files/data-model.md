# Data model: Files in and out

Schema step 7 of the gateway's database (`deploy/postgres/steps/7.sql`;
step 6 belongs to specs/024). The gateway's role reads and writes both
tables. Bytes are not in the database (research R4).

## `files`

| Field | Type | Notes |
| --- | --- | --- |
| `id` | text, primary key | `f_` and 128 random bits. Also the reference and the file's name on disk. |
| `owner` | text | The person. Every query filters on it. |
| `name` | text | As sent or as the agent asked; untrusted; at most 200 characters; never a path. |
| `kind` | text | One of the accepted kinds, decided from the bytes: `pdf`, `jpeg`, `png`, `text`, `markdown`, `csv`, `docx`, `xlsx`, `odt`, `ods`. |
| `size` | bigint | Bytes. |
| `sha256` | text | Of the bytes. |
| `origin` | text | `sent` (the person, in a chat), `made` (an agent wrote or made it), `saved` (copied from another reference on `give`), `added` (the operator). |
| `agent` | text, null | The agent, for `made` and `saved`. |
| `webui_file` | text, null | Open WebUI's file id, for `sent`. Unique per owner: a file is ingested once. |
| `stored_at` | bigint | Seconds. |
| `keep` | boolean | Set only by the person or the operator. |
| `text_state` | text | `none` (not asked yet), `ready`, `empty` (no text found), `failed`. |
| `text` | text, null | Extracted text, when `ready`. |

Rules:

- A row exists only while its bytes do: the row is written after the
  bytes are in place, and deleting removes the row first.
- Removal time is `stored_at` + the retention setting, unless `keep`.
- The owner's total `size` may not pass the workspace limit.
- Deleting a row deletes its grants, and Open WebUI's copy when
  `webui_file` is set (research R2).

## `file_grants`

| Field | Type | Notes |
| --- | --- | --- |
| `id` | text, primary key | In the card's address. |
| `secret_sha256` | text | The secret is only in the address fragment. |
| `file` | text | References `files(id)`, deleted with it. |
| `webui_user` | text | The Open WebUI account the card was made for. |
| `created_at` | bigint | |

## In memory

- **Hand-overs of a turn:** the files `give` named during the current
  chat turn or background piece, by agent, taken when the reply ends or
  the post is made (beside `turns.rs`'s requests and started tasks).

## Settings (`[gateway.files]`)

| Setting | Default | Limits |
| --- | --- | --- |
| `max_file_mb` | 25 | 1 to 100 |
| `workspace_mb` | 1024 | per person |
| `retention_days` | 30 | 1 to 365 |
| `gives_per_turn` | 5 | 1 to 20 |

The extractor's address is an upstream (`upstreams.extract`), the
stub's in stub mode unless `SESH_REAL_EXTRACT=1`.
