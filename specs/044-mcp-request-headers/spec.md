# Feature Specification: An MCP request says its method and its tool in headers

**Feature Branch**: `claude/funny-hypatia-okpbit` (restarted from main once specs/043 merged)
**Created**: 2026-12-08
**Status**: Draft
**Input**: Found while researching Google's Sheets and Slides servers: asked as sesh asks, Google's MCP servers answer HTTP 400 "Header mismatch". The person agreed to fix it in a change of its own, before the next feature.

## Why

sesh reaches a person's calendar, documents and mail through Google's
hosted MCP servers (ADR 0045). Under the protocol version sesh says
(`2026-07-28`), a server may check that a request's headers repeat
what its body says: the method, and for a tool call the tool's name.
Google's servers do. Asked on 2026-12-08, with no token:

| Request (version header and `_meta` as sesh sends them) | Answer |
| --- | --- |
| `tools/list`, no `Mcp-Method` | 400, `-32020` "Header mismatch" |
| `tools/list`, `Mcp-Method: tools/list` | 200, the tools |
| `tools/call`, no `Mcp-Method` | 400, `-32020` |
| `tools/call`, `Mcp-Method: tools/call`, no `Mcp-Name` | 400, `-32020` |
| `tools/call`, `Mcp-Method` and `Mcp-Name: <the tool>` | past the check (401: no token) |
| `tools/call`, `Mcp-Name` of another tool | 400, `-32020` |

The same on the Calendar, Drive, Sheets and Slides servers. sesh sends
neither header, so every call a feature makes of a real Google server
is refused before the grant is looked at, and each feature's `status`
says its server is not there. The fakes never checked, so no test
noticed.

## User Scenarios & Testing

### User Story 1 - A person's agent reaches Google (Priority: P1)

Ana connected her calendar. Her agent asks what is on today; the
gateway's request carries the method and the tool's name in its
headers, Google's server accepts it, and the agent gets her day.

**Why this priority**: it is the whole change; without it no Google
feature works on a real install.

**Independent Test**: a fake server that refuses a request whose
headers do not match its body, as Google's does; every action of
every feature that reaches an MCP server passes against it.

**Acceptance Scenarios**:

1. **Given** a feature calls a tool, **Then** the request says
   `Mcp-Method: tools/call` and `Mcp-Name: <that tool>`, the same
   tool its body names.
2. **Given** a feature checks which tools a server lists, **Then**
   the request says `Mcp-Method: tools/list` and no `Mcp-Name`.
3. **Given** the person answered a service's confirmation, **Then**
   the repeated call says the same two headers.
4. **Given** a server refuses a request for its headers, **Then** the
   agent is told in the core's fixed words that the service refused
   the call, and nothing of the server's text is used.

### User Story 2 - The fakes hold sesh to it (Priority: P2)

A developer changes the MCP caller. Every fake MCP server (the test
feature's, each Google feature's, the stub's on a stack) refuses a
request whose headers do not match its body, with Google's error, so
the unit tests, the feature tests and the stack groups all fail if the
headers are ever dropped or wrong.

**Acceptance Scenarios**:

1. **Given** a request to a fake MCP server without `Mcp-Method`, or
   with one that differs from the body's method, **Then** it answers
   400 with JSON-RPC error `-32020`.
2. **Given** a `tools/call` without `Mcp-Name`, or with one that
   differs from the body's tool, **Then** the same.

### Edge Cases

- A tool's name is fixed text of the feature's own seam, never an
  argument: nothing an agent or a server wrote reaches a header.
- A server that does not check the headers ignores them.

## Requirements

### Functional Requirements

- **FR-001**: Every request the gateway makes of an MCP server MUST
  carry `Mcp-Method`, equal to the JSON-RPC method of its body.
- **FR-002**: Every `tools/call` MUST also carry `Mcp-Name`, equal to
  `params.name` of its body; a `tools/list` carries none.
- **FR-003**: The two headers' values MUST be fixed text of the code
  (the method; the tool name a feature's seam pins), never text from
  an agent, a person or a server.
- **FR-004**: A header-mismatch answer MUST reach the caller only as
  the core's fixed refusal; a `tools/list` so refused is a refusal,
  not an empty list.
- **FR-005**: Every fake MCP server in the repository (in the
  gateway's tests and on the stub) MUST refuse a request whose
  headers do not match its body: HTTP 400, JSON-RPC error `-32020`.
- **FR-006**: The contract every Google feature's seam points at MUST
  say the two headers (`contracts/mcp-request.md`).

## Success Criteria

- **SC-001**: With the headers removed from the caller, tests of the
  core, of each of the three Google features and of a stack group
  fail; with them, all pass.
- **SC-002**: The gateway's `tools/list` and `tools/call` requests,
  replayed against Google's servers without a token, get past the
  header check (200 for the list; 401 for the call).

## Assumptions

- Google's servers check nothing else of the headers than seen above;
  a call with a real token was not made (no account in a session). An
  operator's first `sesh google_calendar status <owner>` on a real
  install shows it.
- No ADR: no boundary, principle or approval rule changes; the
  protocol's own headers were incomplete.
