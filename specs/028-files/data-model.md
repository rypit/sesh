# Data model: Files in and out

Schema step 8 of the gateway's database (`deploy/postgres/steps/8.sql`).

## `files` (the index entry)

| Field | Type | Notes |
| --- | --- | --- |
| `ref` | text, primary key | `f_` and 32 hex digits. What agents use. |
| `owner` | text | The person. Every lookup filters on it. |
| `webui_id` | text | Open WebUI's id for the file. Unique with `owner`. |
| `name` | text | Untrusted; at most 300 characters. |
| `kind` | text | The content type Open WebUI recorded. |
| `size` | bigint | Bytes. |
| `origin` | text | `sent`, `made` (slice 2), `passed` (slice 2). |
| `state` | text | `waiting`, `read`, `unread`. |
| `why` | text | Why it couldn't be read, in the gateway's words. |
| `description`, `subjects` | text | From the model channel; untrusted. |
| `body` | text | The file's text; untrusted. Also in the index, in passages. |
| `created_at`, `read_at` | bigint | Seconds. |

The gateway's role reads and writes it; no other role does.

## In the search index (specs/027)

Each entry is an item of kind `file`: the reference is the item's
reference, the cleaned name its title, the description and subjects its
short fields, the text its body. A result's `read` is
`files.read({ref, from})`. No time to live.

## Rules

- An entry is made when the gateway first sees a file: in a chat's
  record, or in the owner's file list.
- A reference is found only with its owner's name, which comes from the
  calling agent's token.
- An entry whose file Open WebUI no longer has for the owner is removed
  with its index item, the next time it is asked for.

## Settings (`[gateway.files]`)

| Setting | Default | |
| --- | --- | --- |
| `wait_secs` | 20 | a turn's wait, in all, for reading |
| `max_image_bytes` | 8 MiB | a larger image isn't read |
| `max_text_bytes` | 2 MiB | the most of a file's text kept |
| `read_chars` | 6000 | characters one `files.read` returns |
| `max_per_owner` | 5000 | entries one person may have |
| `max_write_bytes` | 1 MiB | the text of one `files.write` |
| `per_turn` | 10 | writes, made documents and hand-overs in one turn, run or piece |
| `max_age_days` | 0 | days after which a file is removed; 0 is never |
