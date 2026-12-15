# Contract: Google's MCP server for Sheets, as `google_sheets` uses it

From the server's own `tools/list` and Google's documentation, read
on 2026-12-08. The request is specs/044's `contracts/mcp-request.md`;
confirmation and errors are specs/039's
`contracts/google-calendar-tools.md`.

| | |
| --- | --- |
| Address | `https://sheetsmcp.googleapis.com`, path `/mcp/v1` |
| Component | `google-sheets` |
| Scope | `https://www.googleapis.com/auth/spreadsheets`, and `https://www.googleapis.com/auth/drive.metadata.readonly` for Drive's `get_file_metadata` (specs/087) |

## Tools and arguments

| Action | Tool | Arguments sent | Fields read |
| --- | --- | --- | --- |
| `get` | `get_spreadsheet` | `spreadsheetId`, `fields` (the fixed mask below) | `content.properties.title`; each `content.sheets[].properties`: `sheetId`, `title`, `gridProperties.rowCount`, `gridProperties.columnCount` |
| `read` | `get_values` | `spreadsheetId`, `range` | `range`, `values` |
| `write` | `update_values` | `spreadsheetId`, `range`, `values` | `content.updatedRange`, `content.updatedCells` |
| `write` (formulas) | `update_formulas` | `spreadsheetId`, `range`, `formulas` | the same |
| `append` | `append_values` | `spreadsheetId`, `range`, `values` | `content.updates.updatedRange`, `content.updates.updatedCells` |
| `clear` | `batch_clear_values` | `spreadsheetId`, `ranges` (one) | `content.clearedRanges[0]` |
| `add_tab` | `update_spreadsheet` | `spreadsheetId`, `requests`: one `{"addSheet": {"properties": {"title"}}}` | `content.replies[0].addSheet.properties`: `sheetId`, `title` |
| `insert` | `insert_dimension` | `spreadsheetId`, `sheetId`, `dimension` (`ROWS` or `COLUMNS`), `startIndex`, `endIndex`, `inheritFromBefore` | none |
| (a change's card; `insert`'s tab) | `get_spreadsheet` | as `get` | as `get` |
| (a write's and a clear's card) | `get_values` | as `read` | as `read` |
| (every change's card; Drive's server, through the core's seam, specs/087) | `get_file_metadata` | `fileId`, `excludeContentSnippets` (`true`) | `ownerName`, else `owner` |

The mask: `properties.title`, `sheets.properties.sheetId`,
`sheets.properties.title`,
`sheets.properties.gridProperties.rowCount`,
`sheets.properties.gridProperties.columnCount`.

Never called: `copy_sheet_to_another_spreadsheet`; any other request
of `update_spreadsheet`; `includeGridData`, `commentsIncluded`,
`writeControl`.

## Shapes

- **Id**: 10 to 200 of letters, digits, `_`, `-`.
- **Range**: `A1`, `A1:C3`, `A:C`, `2:5`, each optionally after a
  tab and `!`; or a tab alone. The agent gives the tab's name plain;
  sesh quotes it (`'It''s'!A1`). A tab's name: 1 to 100 characters,
  no control character.
- **Cell written**: text (at most 1,000 characters), a number, true
  or false; empty text empties the cell. At most 500 cells, every
  row the same width, at most 26 columns.
- **Cell read**: text made plain and cut at 500 characters, a
  number, true or false; anything else is left out as empty. At
  most 2,000 cells; `cut: true` when rows were left out.
- **`insert`**: `before` is a row number from 1 or a column letter;
  `count` 1 to 100. `startIndex = before - 1`,
  `endIndex = startIndex + count`, `inheritFromBefore` when
  `startIndex > 0`.

## To see on a real account

Whether `update_values` parses what looks like a formula or a date
(until then a value starting with `=` is refused and formulas that reach
the web are refused, specs/060);
when a write returns `input_required`; an error's shape for a bad
range, a file that is no spreadsheet and no access; whether `values`
is always present for an empty range.
