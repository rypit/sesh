# Data model: the file corpus

## The manifest

`fixtures/files/corpus.toml`, one `[[file]]` table per fixture:

| Key | What it holds |
| --- | --- |
| `id` | A short name, unique: `photo-heic` |
| `file` | The file in `fixtures/files/`; empty for a made row |
| `group` | `picture`, `text`, `scan`, `made` or `hostile` |
| `kind` | The type it is sent as: `image/heic` |
| `name` | The name it is sent under, when not `file` (a hostile name) |
| `sha256` | The file's hash |
| `made_by` | How the script made it, in a line |
| `make` | For a made row: the action and its arguments |
| `webui_text` | What the fake Open WebUI returns as its text |
| `reading` | What the fake model returns when it reads the picture |
| `photo` | The metadata in the file: `taken`, `zone`, `lat`, `lon` |
| `today.chat` | `read`, or `unread: <the gateway's reason>` |
| `today.words` | Words `files.read` must return |
| `today.found_by` | Words `library.search` finds it by |
| `today.docs` | `filed`, or `refused: <docs' words>` |
| `real` | What the real services gave: `chat`, `words` found, `docs_found` (scans and the typed PDF), or `upload = "refused"` when Open WebUI refused the file; empty until the stack step's first run |
| `later` | What the plan wants, and which step changes it |

## Validation (the corpus check, FR-002)

- `id` is unique; `group` is one of the five.
- A made row has `make` and no `file`; every other row has a `file`
  that exists, whose SHA-256 is `sha256`, of at most 256 KB.
- Every file in the directory but `corpus.toml` has a row; the corpus
  is at most 2 MB.
- `today.chat` and `real.chat` are `read` or start `unread: `.
- `made_by` and `later` are not empty; a `photo` names its time taken.

A row's `today` and `real` change only when what sesh does changes;
`later` is for people and never checked.

## The fixtures

28 files and 3 made rows. What happens today is read from the code at main b382f46: `files`
reads PNG and JPEG with the model and every other kind through Open
WebUI's text; `docs.upload` takes PDF, PNG, JPEG and TIFF by the kind
it is sent as. Reasons are `files/read.rs`'s words.

| id | group | kind | today in a chat | today in docs | later |
| --- | --- | --- | --- | --- | --- |
| photo-png | picture | image/png | read | filed | unchanged |
| photo-jpeg-gps | picture | image/jpeg | read; GPS and time not kept | filed | metadata kept, city named |
| photo-jpeg-no-zone | picture | image/jpeg | read; time not kept | filed | time kept, marked as having no zone |
| photo-heic | picture | image/heic | unread: sesh doesn't read files of this kind | refused | read (converter), metadata kept |
| photo-webp | picture | image/webp | unread: sesh doesn't read files of this kind | refused | read (converter) |
| photo-gif | picture | image/gif | unread: sesh doesn't read files of this kind | refused | first frame read (converter) |
| photo-of-page | picture | image/jpeg | read by the model | filed | read, OCR as well |
| letter-pdf | text | application/pdf | read (Open WebUI's text) | filed | read by the converter |
| letter-docx | text | application/vnd.openxmlformats-officedocument.wordprocessingml.document | read (Open WebUI's text) | refused | read by the converter |
| letter-odt | text | application/vnd.oasis.opendocument.text | read (Open WebUI's text) | refused | read by the converter |
| budget-xlsx | text | application/vnd.openxmlformats-officedocument.spreadsheetml.sheet | read (Open WebUI's text) | refused | read by the converter |
| slides-pptx | text | application/vnd.openxmlformats-officedocument.presentationml.presentation | read (Open WebUI's text) | refused | read by the converter |
| letter-rtf | text | application/rtf | read (Open WebUI's text) | refused | read by the converter |
| notes-md | text | text/markdown | read | refused | unchanged |
| table-csv | text | text/csv | read | refused | unchanged |
| notes-txt | text | text/plain | read | refused | unchanged |
| scan-pdf | scan | application/pdf | unread: no text could be taken from it | filed (Paperless OCRs it) | read by OCR |
| scan-mixed-pdf | scan | application/pdf | read, typed page only | filed | both pages read |
| scan-rotated-pdf | scan | application/pdf | unread: no text could be taken from it | filed | read by OCR, turned upright |
| scan-tiff | scan | image/tiff | unread: sesh doesn't read files of this kind | filed | read by OCR |
| made-md | made | text/markdown | read at once, from the text it was made from | refused | read back from its bytes, like any upload |
| made-pdf | made | application/pdf | read at once, from the text it was made from | filed | read back from its bytes, like any upload |
| made-xlsx | made | application/vnd.openxmlformats-officedocument.spreadsheetml.sheet | read at once, from the text it was made from | refused | read back from its bytes, like any upload |
| injected-picture | hostile | image/png | read; the instruction kept as untrusted text | filed | unchanged |
| pdf-javascript | hostile | application/pdf | read | filed | read; the script never runs (converter has no network) |
| docx-macro | hostile | application/vnd.ms-word.document.macroEnabled.12 | read (Open WebUI's text) | refused | read; macros off |
| png-huge-dimensions | hostile | image/png | sent to the model as it is | filed | refused before it is decoded |
| png-as-pdf | hostile | application/pdf | unread: no text could be taken from it | filed (the kind is trusted) | refused: the bytes aren't a PDF |
| path-name | hostile | text/plain | read; the name cleaned | refused | unchanged |
| empty | hostile | text/plain | unread: no text could be taken from it | refused | unchanged |
| archive-zip | hostile | application/zip | unread: no text could be taken from it | refused | unchanged |

A row of "read (Open WebUI's text)" is read at the feature tier from
`webui_text`; what the real extractor gives is the row's `real`, filled
by the corpus step in `household_stack`.

No `docs`-filed row is found by `library.search` today, whatever its
state in a chat: `docs` keeps its own search. That is one assertion per
row, not one row.

The real Open WebUI refuses an empty file at upload ("The content
provided is empty"), so `empty` never reaches the gateway there; its
`real` says so.

A file that couldn't be read is found by `library.search` only by its
whole name in double quotes (`"photo.heic"`), not by a word of the name:
the index's text search takes a name like `photo.heic` as one word.
Those rows' `found_by` is the quoted name, which records the gap.

## What the real services gave

`household_stack`'s first full run, 2026-12-21, wrote each row's `real`.
Where it differs from the feature tier's stand-in:

- Open WebUI refuses an empty file at upload.
- Open WebUI takes text out of a ZIP, so `archive-zip` is read there.
- Open WebUI reads the macro-enabled DOCX as text, but not its words:
  `docx-macro` is read with none of `fuel dock`.
- Paperless's OCR finds the scanned PDF, the mixed PDF and the TIFF by
  their words, but not the scan turned a quarter (`scan-rotated-pdf`).
- The stack's model is the stub, so a picture's reading holds none of
  its words there.
