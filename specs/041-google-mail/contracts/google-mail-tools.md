# Contract: Google's Gmail MCP server, as `google_mail` uses it

Read from Google's documentation on 2026-12-08
(`developers.google.com/workspace/gmail/api/reference/mcp`, its
`tools_list/<tool>` pages, `…/gmail/api/guides/configure-mcp-server`,
`…/workspace/guides/mcp-elicitation`). Nothing here has run against
Google. "Not said" marks what the pages leave out.

## The server

| | Gmail |
| --- | --- |
| Component | `google-mail` |
| Address | `https://gmailmcp.googleapis.com`, path `/mcp/v1` |
| Tools it lists | 30; `/mcp/v1self` (not used) lacks the sends |
| APIs to enable | `gmail.googleapis.com`, `gmailmcp.googleapis.com` |

Stateless Streamable HTTP, protocol `2026-07-28`, the headers and
`_meta` of specs/039's `contracts/google-calendar-tools.md` "The
server", form elicitation declared. The OAuth client needs "Use this
client for an AI-powered agent".

## Scope

`https://www.googleapis.com/auth/gmail.modify`: every mapped tool's
page lists it among "requires one of the following". It gives neither
permanent deletion (`https://mail.google.com/`) nor settings
(`gmail.settings.basic`, for filters).

## What each action sends

| Action | Tool | Arguments sent | Fields mapped from the result |
| --- | --- | --- | --- |
| `find` | `search_threads` | `query` (built by the feature), `pageSize`, `pageToken`, `view: "THREAD_VIEW_METADATA_ONLY"` | `threads[]`: `id`, `messageCount`, and of its messages `subject`, `sender`, `date`, `snippet`, `labelIds` (only whether `UNREAD` is among them); `nextPageToken`; `omittedContent.omittedReasonCounts` (summed to one number) |
| `thread` | `get_thread` | `threadId`, `messageFormat: "PLAIN_TEXT"` | `id`, `messageCount`, `viewUrl`, `messages[]`: `id`, `sender`, `toRecipients`, `ccRecipients`, `date`, `subject`, `plaintextBody`, `attachments[]` (`filename`, `mimeType`) |
| `labels` | `list_labels` | none | `labels[]`: `labelId`, `name`, `labelType` (only `USER` ones are returned) |
| (a tidying ask's about) | `get_thread` | `threadId`, `messageFormat: "METADATA_ONLY"` | the first message's `subject` and `sender`, `messageCount` |
| (a send's about, when it answers a message) | `get_message` | `messageId`, `messageFormat: "METADATA_ONLY"` | `subject`, `sender` |
| `draft` | `create_draft` | `to`, `cc`, `bcc`, `subject`, `body`, `replyToMessageId`, `attachments[]` (`filename`, `mimeType`, `content`) | `id`, `threadId` |
| `send` | `send_message` | `to`, `cc`, `bcc`, `subject`, `body`, `replyToMessageId`, `attachments[]` | `id`, `threadId` |
| `archive` | `unlabel_thread` | `threadId`, `labelIds: ["INBOX"]` | none |
| `label` | `list_labels`, then `label_thread` or `unlabel_thread` | `threadId`, `labelIds: [<one id>]` | none |
| `trash` | `trash_thread` | `threadId` | none |
| `status` | `tools/list` | none | the tools' names |

The query: each given field becomes one term, joined by spaces:
the words (with `: ( ) { } " -` and control characters made spaces),
`from:<address>`, `to:<address>`, `after:YYYY/MM/DD`,
`before:YYYY/MM/DD`, `is:unread`, `has:attachment`,
`in:inbox` or `in:sent`. `includeTrash` is never sent. There is no
label term: Gmail's `label:` takes a label's name, which is the
person's own text, and `labels` gives ids.

Never sent: `htmlBody`, `includeSignature`, `draftId`,
`replyThreadId`, `inline`, `includeTrash`, any other view or format,
and no call of `reply`, `forward`, `get_draft`, `list_drafts`,
`update_draft`, `label_message`, `unlabel_message`,
`update_message_labels`, `trash_message`, the `untrash` tools, the
spam tools, the sensitive-label tools, `create_label`, `update_label`,
`create_filter`, `list_filters`.

## When Google asks

As Calendar and Drive: `resultType: "input_required"`,
`inputRequests.approval_choice`, `requestState`; the same call again
with the state and the answer. By its guide Google asks for "sending
an email to a recipient, trashing a message or thread"; a draft runs
unasked. A trash offers only `ALLOW_ONCE` and `DENY_ONCE`. A send may
offer `ALLOW_TOOL_ALWAYS` and `ALLOW_AUDIENCE_ALWAYS`: sesh shows and
sends neither for a change, only `ALLOW_ONCE` and `DENY_ONCE`
(specs/039). Permanent deletion is blocked for third-party agents.

Errors mapped to fixed words: `UserDeniedAction`, `AdminPolicyBlock`,
`MissingRequiredClientCapability`, as specs/039.

## Not said

- Whether `gmail.modify` alone is enough at consent (the setup guide
  lists `gmail.readonly`, `gmail.compose` and `gmail.modify`).
- Which fields of a message `THREAD_VIEW_METADATA_ONLY` and
  `METADATA_ONLY` fill.
- Limits on recipients, subject, body or the size of a request.
- The order of a thread's messages (taken as oldest first).
- Whether a repeated call after a confirmation must carry the same
  base64 attachments byte for byte (it does here: the core repeats
  the stored call).
