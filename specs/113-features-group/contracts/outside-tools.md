# Contract: a tool server's tools, an authority's services, and the status of a grant

## What a feature declares

```rust
pub const SHEETS: Outside = Outside {
    component: "google-sheets",
    hosts: Hosts::At("https://sheetsmcp.googleapis.com"),
    reply_max: 4 << 20,
    secs: 30,
    gap_ms: 0,
    tools: &[GET_SPREADSHEET, GET_VALUES, /* … */],
    services: &["sheetsmcp.googleapis.com", "sheets.googleapis.com"],
};
```

- `tools`: every tool the feature calls on this server. Empty for a
  service that is not a tool server.
- `services`: what the project of the person's client must have turned
  on to reach it, by the authority's own ids. Empty: nothing.

The Drive seam (`core/seams/google_drive.rs`) holds Drive's host,
limits and services once (`DRIVE`, no tools), and `OWNERS`: `DRIVE`
with the one tool that names a file's owner. A feature that maps more
of Drive declares `Outside { tools: MINE, ..google_drive::DRIVE }`.

| Feature | Declares | Tools |
| --- | --- | --- |
| `google_calendar` | its server | its mapped tools |
| `google_mail` | its server | its mapped tools |
| `google_docs` | Docs' server; Drive | `update_doc`; Drive's five |
| `google_sheets` | Sheets' server; `google_drive::OWNERS` | its eight; `get_file_metadata` |
| `google_slides` | Slides' server; `google_drive::OWNERS` | its three; `get_file_metadata` |
| `google_contacts` | the People API (not a tool server) | none |

Which module holds which host is unchanged.

## The rule

`cx.mcp(component, tool, arguments)`:

1. the feature declares an `Outside` for `component` (else refused, as
   `cx.outside` refuses today);
2. `tool` is among that declaration's `tools`; else the call is
   refused with `Refusal::Unavailable` and the core's fixed words,
   nothing is sent, the grant's token is not read, and a log line
   names the feature, the component and the tool;
3. then as before.

`cx.rest` is unchanged.

## An authority's services

`Feature::services()`: the `services` of the feature's outside list,
in its order, each id once. The connect card's "turn these on" page
(`oauth::turn_on_address`) is built from it. `Grant` has no `services`
field.

For each of the six features the list is today's, in today's order.

## The status of a grant

`crate::core::grants::STATUS` is an `Action`: id `status`, a read,
offered as a command only. A feature that declares a grant lists it
among its actions; the operator runs it as
`sesh <feature> status <owner>`.

It answers, for the owner named:

```json
{ "client": true, "connected": true, "server": true, "missing": [] }
```

- `client`: the person's client is stored.
- `connected`: they connected this feature.
- `server` and `missing`, only where the feature declares tools:
  `server` is whether every declared tool server could be asked for
  its list (it needs no grant); `missing` the declared tools that no
  list had, in declared order. When a server can't be asked, `server`
  is false and `missing` is empty.

A feature that declares no tools (`google_contacts`) answers the first
two alone, as it does today. `google_docs` answered `servers`; it now
answers `server`.

The conformance walk fails a feature with a grant whose `status`
action is not this one.
