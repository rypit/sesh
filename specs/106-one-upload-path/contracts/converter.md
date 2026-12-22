# Contract: the converter

The converter (`crates/sesh-converter`) listens on port 8000 of the
internal network `convert`. Only the gateway's `core/seams/converter.rs`
calls it. Everything it returns is untrusted: the gateway keeps only
the fields below, typed, and stores text as untrusted.

## `POST /read?kind=<mime>&from=<n>&pages=<n>`

The body is the file's bytes (at most 26 MB). `kind` is the type the
file arrived with; `from` (1-based) and `pages` choose a PDF's batch and
are ignored for other kinds.

Answer, `200` with JSON:

```json
{
  "is": "pdf | picture | office | text | other",
  "refused": null,
  "text": "…",
  "pages": 12,
  "read": [1, 10],
  "ocr": 3,
  "image": "<base64 JPEG, pictures only>",
  "ocr_text": "<pictures only>",
  "facts": {
    "taken": "2026-06-12T07:12:00", "zone": "+02:00",
    "camera": "…", "width": 640, "height": 480,
    "lat": 60.3975, "lon": 5.3242,
    "created": "2026-01-02T10:00:00", "author": "…"
  }
}
```

`refused` is one of `not_its_kind` (the bytes are not what `kind`
says), `too_many_pixels`, `archive`, `unknown_kind`, `empty`,
`unreadable` (a tool failed on it), `too_large`, `too_slow`, or null.
With a refusal, the other fields may be absent. Every field may be
absent; the gateway reads none it doesn't know.

## `POST /strip?kind=<mime>`

The body is a picture's bytes. Answer `200` with the same picture
without location metadata (GPS and XMP geotags), or `422` when it can't
be stripped, in which case the gateway passes nothing on.

## Limits

Each tool runs with a deadline (60 s, 120 s for a batch in all), in a
fresh directory removed after the request. The converter has no
network but this one, no secrets, and a read-only root.
