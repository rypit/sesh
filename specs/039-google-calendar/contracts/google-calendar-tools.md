# Contract: Google's Calendar MCP server, as `google_calendar` uses it

From Google's documentation as read on 2026-12-08
(`developers.google.com/workspace/calendar/api/v3/reference/mcp`,
`/workspace/guides/configure-mcp-servers`, `/workspace/guides/mcp-elicitation`).
This file is what `features/google_calendar/client.rs` is written to
and what its fake answers as. Nothing here is read from the server at
run time: its `tools/list` is checked against this by `sesh doctor`,
never adopted.

## The server

| | |
| --- | --- |
| Address | `https://calendarmcp.googleapis.com`, path `/mcp/v1` |
| Transport | stateless streamable HTTP; no `initialize` session |
| Request headers | `Authorization: Bearer <access token>`, `Content-Type: application/json`, `Accept: application/json, text/event-stream`, `MCP-Protocol-Version: 2026-07-28`, `Accept-Language`, and `Mcp-Method` and `Mcp-Name` repeating the body (specs/044 `contracts/mcp-request.md`) |
| Request `_meta` | `io.modelcontextprotocol/protocolVersion` `2026-07-28`; `…/clientInfo` `{name, version}`; `…/clientCapabilities` `{"elicitation": {"form": {}}}` |
| Reply | JSON, or an event stream whose `data:` lines are JSON-RPC |
| `tools/list` | needs no token |
| `tools/call` | needs a token with the tool's scopes |

`/mcp/v1self` (no `delete_event`, fewer results) is not used.

## OAuth

- Authorization server `https://accounts.google.com/`; tokens at
  `oauth2.googleapis.com`. No dynamic client registration.
- A web-application client, made in personal mode, marked "Use this
  client for an AI-powered agent", in a project with the Calendar MCP
  API (`calendarmcp.googleapis.com`) and the Calendar API
  (`calendar-json.googleapis.com`) enabled.
- The authorization request asks for offline access
  (`access_type=offline`) and `prompt=consent`, or no refresh token is
  returned.
- Scopes the setup guide lists for Calendar:
  `calendar.calendarlist.readonly`, `calendar.events.freebusy`,
  `calendar.events.readonly`, `calendar.events` (each under
  `https://www.googleapis.com/auth/`).

## Tools and what sesh sends

sesh sends only the arguments in the third column. Every other
argument the server takes is never sent.

| Action | Tool | Arguments sent | Google's listed access |
| --- | --- | --- | --- |
| `calendars` | `list_calendars` | `pageSize` | read |
| `events` | `list_events` | `calendarId`, `startTime`, `endTime`, `timeZone`, `fullText`, `pageSize`, `orderBy` | read |
| `event` | `get_event` | `eventId`, `calendarId` | read |
| `find` | `search_events` | `query`, `pageSize` (the primary calendar only) | read |
| `free` | `suggest_time` | `startTime`, `endTime`, `timeZone`, `durationMinutes`, `attendeeEmails` | read |
| `add` | `create_event` | `summary`, `startTime`, `endTime`, `timeZone`, `allDay`, `calendarId`, `description`, `location`, `attendees[].email`, `recurrenceData` | write |
| `change` | `update_event` | `eventId`, `calendarId`, `summary`, `startTime`, `endTime`, `timeZone`, `allDay`, `description`, `location`, `addedAttendees[].email`, `removedAttendeeEmails` | write |
| `remove` | `delete_event` | `eventId`, `calendarId` | write; `/mcp/v1` only |
| `respond` | `respond_to_event` | `eventId`, `calendarId`, `responseStatus`, `responseComment` | write |

Never sent: `pageToken` (one bounded page), `notificationLevel` (the
server's default, which tells guests), `addGoogleMeetUrl`,
`googleMeetUrl`, `attachments`, `overrideReminders`,
`useDefaultReminders`, `visibility`, `colorId`, `guestPermissions`,
`availability`, `eventType`, `workingLocationProperties`, the
deprecated `attendeeEmails` of `create_event`, and `suggest_time`'s
`preferences`.

Times: `startTime` and `endTime` are ISO 8601 local times with no
offset (`2026-04-30T10:00:00`); a zone, when the person named one, is
an IANA name in `timeZone`. An all-day event is `allDay: true` from
the first day to the day after the last.

`description` may hold HTML, in and out: sesh sends plain text and
makes what it reads plain.

## What sesh reads from a result

An event: its id, calendar, `summary`, start, end, zone, all-day,
`location`, `description`, attendees (`email`, `displayName`,
`responseStatus`, `self`, `organizer`), and whether it recurs. A
calendar: its id and name. A free time: its start and end. Nothing
else is mapped, and a link in a result is never returned as a link.

The exact field names of `Event`, `CalendarListItem` and `TimeSlot`
are taken from the tool reference pages when `client.rs` is written,
and pinned in its tests.

## When the server asks

A `tools/call` may return `resultType: "input_required"` in place of a
result, with:

- `inputRequests.approval_choice`: an `elicitation/create` request,
  `mode: "form"`, whose `params.message` is Markdown and whose
  `requestedSchema.properties.approval_choice` has a `title` and
  parallel `enum` and `enumNames`.
- `requestState`: an opaque string, bound to the call's arguments.

The call is finished by repeating `tools/call` with the same name and
arguments, plus `params.requestState` and
`params.inputResponses.approval_choice`. A pending one lasts seven
days.

| Choice | Meaning | sesh offers it |
| --- | --- | --- |
| `ALLOW_ONCE` | run this call | always |
| `DENY_ONCE` | don't; the call ends `UserDeniedAction` | always |
| `ALLOW_TOOL_ALWAYS` | and future calls of this tool | for a read only |
| `ALLOW_RESOURCE_ALWAYS`, `ALLOW_AUDIENCE_ALWAYS`, `ALLOW_OWNER_ALWAYS` | and future calls on the same thing, to the same people, from the same owner | never |

Trashing and deleting offer only the first two. A saved "always"
lasts 90 days at Google and can't be listed or revoked from a client.

Errors sesh names: `UserDeniedAction`, `AdminPolicyBlock`,
`MissingRequiredClientCapability` (a fault in sesh's request), and a
401 or 403 "The caller does not have permission" (no grant, a missing
scope, a service not enabled, or a client not marked for an agent).
