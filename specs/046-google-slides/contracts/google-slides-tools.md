# Contract: Google's MCP server for Slides, as `google_slides` uses it

From the server's own `tools/list` and Google's documentation, read
on 2026-12-08. The request is specs/044's `contracts/mcp-request.md`;
confirmation and errors are specs/039's
`contracts/google-calendar-tools.md`.

| | |
| --- | --- |
| Address | `https://slidesmcp.googleapis.com`, path `/mcp/v1` |
| Component | `google-slides` |
| Scope | `https://www.googleapis.com/auth/presentations`, and `https://www.googleapis.com/auth/drive.metadata.readonly` for Drive's `get_file_metadata` (specs/087) |

## Tools and arguments

| Action | Tool | Arguments sent | Fields read |
| --- | --- | --- | --- |
| `get` | `read_presentation` | `presentationId`, `fields` (the deck mask) | `content.title`; each `content.slides[]`: `objectId`, its page elements' text |
| `read` | `read_slide_page` | `presentationId`, `pageId`, `fields` (the slide mask) | `content.pageElements[]`: `objectId`, `shape.placeholder.type`, `shape.text`, `table` cells' text; `content.slideProperties.notesPage`: `notesProperties.speakerNotesObjectId` and that shape's text |
| `add_slide` | `update_presentation` | `presentationId`, `requests`: `createSlide`, then an `insertText` for the title and for the body, each if given | `content.replies` |
| `set_text` | `update_presentation` | `presentationId`, `requests`: `deleteText` (all; only when the box holds text), then `insertText` (only when the new text isn't empty) | `content.replies` |
| `replace_text` | `update_presentation` | `presentationId`, `requests`: one `replaceAllText` | `content.replies[0].replaceAllText.occurrencesChanged` |
| `move_slide` | `update_presentation` | `presentationId`, `requests`: one `updateSlidesPosition` | `content.replies` |
| `remove_slide` | `update_presentation` | `presentationId`, `requests`: one `deleteObject` | `content.replies` |
| (a change's card; `move_slide`'s and `remove_slide`'s slide) | `read_presentation` | as `get` | as `get` |
| (`set_text`'s box and its card) | `read_slide_page` | as `read` | as `read` |
| (every change's card; Drive's server, through the core's seam, specs/087) | `get_file_metadata` | `fileId`, `excludeContentSnippets` (`true`) | `ownerName`, else `owner` |

The deck mask: `title`,
`slides(objectId,pageElements(objectId,shape(placeholder.type,text.textElements.textRun.content)))`.

The slide mask: `objectId`,
`pageElements(objectId,shape(placeholder.type,text.textElements.textRun.content),table.tableRows.tableCells.text.textElements.textRun.content)`,
`slideProperties.notesPage(notesProperties.speakerNotesObjectId,pageElements(objectId,shape.text.textElements.textRun.content))`.

Never called: `read_slide_page_thumbnail`; any other request kind of
`update_presentation`; `commentsIncluded`, `writeControl`.

## The requests sesh builds

- `{"createSlide": {"objectId", "insertionIndex"?, "slideLayoutReference": {"predefinedLayout"}, "placeholderIdMappings"?: [{"layoutPlaceholder": {"type", "index": 0}, "objectId"}]}}`
- `{"insertText": {"objectId", "insertionIndex": 0, "text"}}`
- `{"deleteText": {"objectId", "textRange": {"type": "ALL"}}}`
- `{"replaceAllText": {"containsText": {"text", "matchCase"}, "replaceText"}}`
- `{"updateSlidesPosition": {"slideObjectIds": [one], "insertionIndex"}}`
- `{"deleteObject": {"objectId"}}`

## Shapes

- **Presentation's id**: 10 to 200 of letters, digits, `_`, `-`.
- **Object id** (a slide, a box): 1 to 50 of letters, digits, `_`,
  `-`, `:`. Ids sesh makes for a new slide and its placeholders:
  `sesh_` and 20 hexadecimal digits, then `_s`, `_t` or `_b`.
- **Layout**: `blank` (`BLANK`), `title` (`TITLE_ONLY`: a `TITLE`
  placeholder), `title_and_body` (`TITLE_AND_BODY`: `TITLE` and
  `BODY`). A title needs a layout with one; a body needs
  `title_and_body`.
- **Text written**: at most 5,000 characters; a title at most 300 on
  one line. **Text looked for** by `replace_text`: 1 to 300
  characters; what replaces it at most 1,000.
- **Text read**: a box's text runs joined, control characters but the
  line break dropped, cut at 2,000 characters; at most 100 boxes a
  slide; a heading in `get` is the title placeholder's text (or else
  the first text on the slide), on one line, cut at 300; at most 300
  slides.
- **A box's kind**: the placeholder's type in small letters
  (`title`, `centered_title`, `subtitle`, `body`, ...), `text` for a
  shape without one, `table` for a table (read only).
- **`move_slide`**: `to` is the place from 1 the slide ends at. Sent
  as Google counts, before the move: `to - 1` when the slide moves
  towards the start, `to` when it moves towards the end; a slide
  already there sends nothing. `to` past the end is the end.
- **`add_slide`**: `before` is the number of the slide it goes in
  front of (`insertionIndex = before - 1`); left out, it goes last.

## To see on a real account

Whether the field masks are accepted as written; that `TITLE_ONLY`
and `TITLE_AND_BODY` carry `TITLE` and `BODY` at index 0 in a custom
theme; that the speaker notes' shape takes `insertText` by its id
when it was never written to; when a change returns
`input_required`; an error's shape for a missing object and for a
file that is no presentation.
