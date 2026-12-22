# Data Model: One path for every file in sesh

## `files` (changed)

| Column | Type | Note |
| --- | --- | --- |
| id | text `f_<32 hex>` | the agent's id |
| owner | text | the transaction's; forced row-level security |
| stored | text, **null allowed** | the chat app's id: set for a sent file, and for any file once handed to the person |
| name, kind, size, origin | as today | origin `sent`, `made`, `passed` |
| sha256 | text, 64 hex | of the bytes on the volume |
| state | `waiting`, `reading`, `read`, `unread` | `reading`: a PDF with batches left |
| why | text | the gateway's own words |
| description, subjects, body | as today | untrusted |
| pages | int, null | a PDF's pages |
| pages_read | int | pages read so far |
| kept | bool | exempt from the age limit |
| title | text ≤ 120 | untrusted |
| tags | text[] ≤ 10 of ≤ 40 | untrusted |
| taken | text `YYYY-MM-DDTHH:MM:SS`, null | when taken (picture) or created (document), as the file says |
| zone | text `±HH:MM`, null | null when the file gives none |
| camera | text ≤ 120, null | make and model |
| width, height | int, null | pixels |
| lat, lon | double, null | never in a summary, the index or a log |
| author | text ≤ 120, null | the file's claim |
| created_at, seq, read_at | as today | |

`UNIQUE (owner, stored)` stays; nulls don't collide.

## The bytes (the gateway's volume)

| Path | Note |
| --- | --- |
| `/var/lib/sesh/files/<owner folder>/<id>` | the folder is the first 32 hex digits of the SHA-256 of the owner's id; `id` is the entry's (`f_` and 32 hex digits); at most `max_pass_bytes` |

Only the core names a path (`core/blobs.rs`), from the transaction's
owner. A file with no entry older than an hour is removed by the
feature's housekeeping.

## State

```text
waiting ──read──▶ read
   │                ▲
   └─PDF, pages left─▶ reading ──last batch──┘
   └─refused / no text──▶ unread (why)
```

## What the agent sees (`files.list`, `files.read`)

id, name, kind, size, from, read, kept, title, tags, description,
subjects, status (not read yet; reading N of M pages; can't be read:
why), taken (with zone, or "local time"), camera, width × height,
pages, author. Never lat or lon.

## The corpus (`fixtures/files/corpus.toml`)

Each row's `today` is rewritten to what this path does (`chat` state,
`words`, `found_by`; `docs` goes). A new optional `converter` table per
row is what the feature test's fake converter answers for that file:
`{ is, text?, ocr_text?, refused?, pages?, facts? }`. `real` is
re-recorded from `household_stack`.
