# Contract: Google's Drive and Docs MCP servers, as `google_docs` uses them

Read from Google's documentation on 2026-12-08
(`developers.google.com/workspace/drive/api/reference/mcp`,
`…/workspace/docs/api/reference/mcp`, their `tools_list/<tool>` pages,
`…/workspace/guides/mcp-elicitation`). Nothing here has run against
Google. "Not said" marks what the pages leave out.

## The servers

| | Drive | Docs |
| --- | --- | --- |
| Component | `google-drive` | `google-docs` |
| Address | `https://drivemcp.googleapis.com`, path `/mcp/v1` | `https://docsmcp.googleapis.com`, path `/mcp/v1` |
| Tools it lists | 18 | 2 (`read_doc`, `update_doc`) |
| APIs to enable | `drive.googleapis.com`, `drivemcp.googleapis.com` | `docs.googleapis.com`, `docsmcp.googleapis.com` |

Both: stateless Streamable HTTP, POST only, protocol `2026-07-28`, the
headers and `_meta` of specs/039's `contracts/google-calendar-tools.md`
"The server", form elicitation declared. `/mcp/v1self` is not used.
The OAuth client needs "Use this client for an AI-powered agent".

## Scopes

`drive.readonly` (find, recent, read, a file's metadata), `documents`
(`update_doc`), `drive.file` (`create_file`), each under
`https://www.googleapis.com/auth/`.

## What each action sends

| Action | Server, tool | Arguments sent | Fields mapped from the result |
| --- | --- | --- | --- |
| `find` | Drive, `search_files` | `query` (built by the feature: `fullText contains '<words>'`, and `mimeType = '<type>'` for a kind; `trashed` left at its default, false), `pageSize`, `pageToken`, `snippetVerbosity: "BRIEF"` | `files[]`: `id`, `title`, `mimeType` → `kind`, `modifiedTime`, `ownerName` or `owner`, `contentSnippet`, `viewUrl`; `nextPageToken` |
| `recent` | Drive, `list_recent_files` | `pageSize`, `snippetVerbosity: "BRIEF"` | as `find` |
| `read` | Drive, `read_file_content` | `fileId` | `title`, `fileContent` (windowed by the feature), `viewUrl` |
| (an edit's check) | Drive, `get_file_metadata` | `fileId`, `excludeContentSnippets: true` | `title`, `mimeType`, `trashed` |
| `create` | Drive, `create_file` | `title`, `textContent`, `contentMimeType: "text/plain"` | `id`, `title`, `viewUrl` |
| `append` | Docs, `update_doc` | `documentId`, `requests: [{"insertText": {"text", "endOfSegmentLocation": {}}}]` | none |
| `replace` | Docs, `update_doc` | `documentId`, `requests: [{"replaceAllText": {"containsText": {"text", "matchCase"}, "replaceText"}}]` | `replies[0].replaceAllText.occurrencesChanged`, if there |
| `status` | both, `tools/list` | none | the tools' names |

Never sent: `includeComments`, `includeRichMetadata`,
`includeExternalityState`, `orderBy`, `parentId`, `base64Content`,
`disableConversionToGoogleType`, `pregeneratedId`, `writeControl`,
`searchByRegex`, `tabsCriteria`, any other `update_doc` request.

## When Google asks

As Calendar: `resultType: "input_required"`, `inputRequests.approval_choice`
(a form with `enum` and `enumNames`), `requestState`; the same call
again with `requestState` and
`inputResponses.approval_choice = {"action": "accept", "content":
{"approval_choice": …}}` at the top of `params`. A denial is
`DENY_ONCE`. The choices sesh sends: `ALLOW_ONCE`, `DENY_ONCE`, and
`ALLOW_TOOL_ALWAYS` for a read when offered. Never
`ALLOW_RESOURCE_ALWAYS`, `ALLOW_OWNER_ALWAYS`, `ALLOW_AUDIENCE_ALWAYS`.

By default Google asks for a write that changes something shared and,
by policy, for a read of what others shared; creating a private file
runs unasked. A changed argument on the repeat is a new question.

Errors mapped to fixed words: `UserDeniedAction` and
`AdminPolicyBlock` (`isError: true`, the reason in
`_meta["google.com/error"].details[].reason`) → refused;
`MissingRequiredClientCapability` (JSON-RPC `-32021`) → unavailable.

## Not said

- The size limits of `query`, `pageSize`, `textContent`, `requests`.
- Whether `update_doc`'s replies carry `occurrencesChanged`.
- Which content types besides `text/plain` become a Google Doc.
- Whether `fullText` search works under `drive.readonly` on a personal
  account in personal mode (the tool's page lists the scope).
- GA or preview status of either server (only the comment tools are
  marked Developer Preview).
