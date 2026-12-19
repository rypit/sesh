//! google_sheets' seam (constitution VIII; ADR 0047 d1, d3): the one
//! module that holds the Sheets server's host, its scope and the names
//! of its tools. It reaches the server through the core's `cx.mcp` only,
//! with the person's grant, and maps what comes back.
//!
//! - It sends the arguments `contracts/google-sheets-tools.md` lists for
//!   each tool and no other.
//! - A range is parsed here and written back in sesh's own text, its tab
//!   quoted: an agent never writes what Google reads as a range.
//! - It reads only the mapped fields of a result. Every cell and title
//!   was written by someone else: markup is made plain and text is cut.
//! - The server's own list of tools is read for its names alone
//!   ([`missing`]); nothing in it configures anything.

use crate::core::cx::{Cx, Refusal};
use crate::core::declare::{Hosts, Outside};
use crate::core::input::Cell;
use crate::core::mcp_out::content;
use crate::core::seams::google_drive;
use crate::core::text::{cut, strip_tags};
use serde_json::{Value, json};

/// Google's hosted MCP server for Sheets, unless the operator puts it
/// elsewhere (a test stack's fake).
pub const SHEETS: Outside = Outside {
    component: "google-sheets",
    hosts: Hosts::At("https://sheetsmcp.googleapis.com"),
    reply_max: 4 << 20,
    secs: 30,
    gap_ms: 0,
};

/// What the project of the person's client must have turned on for this
/// feature, by Google's ids: its MCP service and its API, and Drive's,
/// which it asks who owns a file (specs/096 FR-002). The connect card
/// offers Google's page that turns them on.
pub const SERVICES: &[&str] = &[
    "sheetsmcp.googleapis.com",
    "sheets.googleapis.com",
    google_drive::MCP_SERVICE,
    google_drive::API_SERVICE,
];

/// The scopes the mapped tools need: the person's spreadsheets, and of
/// the rest of their Drive only a file's name and owner, so a change card
/// can say whose spreadsheet it is (specs/087, ADR 0083).
pub const SCOPES: &[&str] = &[
    "https://www.googleapis.com/auth/spreadsheets",
    google_drive::METADATA,
];

pub const GET_SPREADSHEET: &str = "get_spreadsheet";
pub const GET_VALUES: &str = "get_values";
pub const UPDATE_VALUES: &str = "update_values";
pub const UPDATE_FORMULAS: &str = "update_formulas";
pub const APPEND_VALUES: &str = "append_values";
pub const BATCH_CLEAR_VALUES: &str = "batch_clear_values";
pub const INSERT_DIMENSION: &str = "insert_dimension";
pub const UPDATE_SPREADSHEET: &str = "update_spreadsheet";

/// Every tool an action maps to. No other is ever called.
pub const TOOLS: &[&str] = &[
    GET_SPREADSHEET,
    GET_VALUES,
    UPDATE_VALUES,
    UPDATE_FORMULAS,
    APPEND_VALUES,
    BATCH_CLEAR_VALUES,
    INSERT_DIMENSION,
    UPDATE_SPREADSHEET,
];

/// The only fields of a spreadsheet ever asked for.
const MASK: &[&str] = &[
    "properties.title",
    "sheets.properties.sheetId",
    "sheets.properties.title",
    "sheets.properties.gridProperties.rowCount",
    "sheets.properties.gridProperties.columnCount",
];

/// The most of a title or a tab's name returned.
pub const LINE_MAX: usize = 300;
/// The most of one cell's text a read returns.
pub const CELL_MAX: usize = 500;
/// The most cells one read returns.
pub const READ_CELLS: usize = 2000;
/// The most cells one change writes.
pub const WRITE_CELLS: usize = 500;
/// The most characters of one written cell.
pub const WRITE_CHARS: usize = 1000;
/// The most columns one change writes.
pub const WRITE_COLUMNS: usize = 26;
/// The most tabs of a spreadsheet returned.
pub const TABS_MAX: usize = 200;

/// One tool call with the person's grant: the result's content.
pub async fn call(cx: &Cx<'_>, tool: &'static str, arguments: Value) -> Result<Value, Refusal> {
    Ok(content(&cx.mcp(SHEETS.component, tool, arguments).await?))
}

/// The mapped tools the server doesn't list.
pub async fn missing(cx: &Cx<'_>) -> Result<Vec<&'static str>, Refusal> {
    let listed = cx.mcp_tools(SHEETS.component).await?;
    Ok(TOOLS
        .iter()
        .copied()
        .filter(|t| !listed.iter().any(|l| l == t))
        .collect())
}

/// Whether `s` is shaped like a spreadsheet's id.
pub fn valid_id(s: &str) -> bool {
    (10..=200).contains(&s.len())
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// Whether `s` may be a tab's name: some text, bounded, on one line.
pub fn valid_tab(s: &str) -> bool {
    let n = s.chars().count();
    (1..=100).contains(&n) && !s.trim().is_empty() && !s.chars().any(char::is_control)
}

/// A tab's name as a range names it: quoted, a quote in it doubled.
fn quoted(tab: &str) -> String {
    format!("'{}'", tab.replace('\'', "''"))
}

/// One end of a range of cells: a column, a row, or both (`B`, `7`,
/// `B7`), in capitals. `whole` asks for both.
fn end(s: &str, whole: bool) -> Option<String> {
    let letters: String = s.chars().take_while(char::is_ascii_alphabetic).collect();
    let digits = &s[letters.len()..];
    let ok = letters.len() <= 3
        && digits.len() <= 7
        && digits.chars().all(|c| c.is_ascii_digit())
        && !digits.starts_with('0')
        && !(letters.is_empty() && digits.is_empty())
        && (!whole || (!letters.is_empty() && !digits.is_empty()));
    ok.then(|| format!("{}{digits}", letters.to_ascii_uppercase()))
}

/// The cells part of a range (`A1`, `A1:C3`, `A:C`, `2:5`), in capitals.
fn cells(s: &str) -> Option<String> {
    match s.split_once(':') {
        None => end(s, true),
        Some((a, b)) => Some(format!("{}:{}", end(a, false)?, end(b, false)?)),
    }
}

/// The agent's range as Google is given it: the cells checked and in
/// capitals, the tab (plain, or already quoted) quoted by sesh. A text
/// that is no range of cells is a tab alone. `None` when it is neither.
pub fn range(given: &str) -> Option<String> {
    let s = given.trim();
    if s.is_empty() || s.chars().count() > 200 {
        return None;
    }
    let (tab, rest) = match s.rsplit_once('!') {
        Some((tab, rest)) => (Some(tab), Some(rest)),
        None if cells(s).is_some() => (None, Some(s)),
        None => (Some(s), None),
    };
    let tab = match tab {
        Some(t) => {
            // A name the agent quoted as Google does is unquoted first.
            let plain = match t.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')) {
                Some(inner) if !inner.is_empty() => inner.replace("''", "'"),
                _ => t.to_string(),
            };
            if !valid_tab(&plain) {
                return None;
            }
            Some(quoted(&plain))
        }
        None => None,
    };
    let rest = match rest {
        Some(r) => Some(cells(r)?),
        None => None,
    };
    Some(match (tab, rest) {
        (Some(t), Some(r)) => format!("{t}!{r}"),
        (Some(t), None) => t,
        (None, Some(r)) => r,
        (None, None) => return None,
    })
}

/// A column's letters as its number from 1 (`A` is 1, `AA` is 27).
pub fn column(letters: &str) -> Option<u64> {
    let ok = (1..=3).contains(&letters.len()) && letters.chars().all(|c| c.is_ascii_alphabetic());
    ok.then(|| {
        letters
            .chars()
            .fold(0, |n, c| n * 26 + (c.to_ascii_uppercase() as u64 - 64))
    })
}

/// One line of outside text: plain, single-spaced, cut.
fn line(v: &Value) -> Option<String> {
    let s = strip_tags(v.as_str()?);
    (!s.is_empty()).then(|| cut(&s, LINE_MAX))
}

/// A tab of a spreadsheet, as Google has it.
pub struct Tab {
    pub id: i64,
    pub title: String,
    pub rows: Option<u64>,
    pub columns: Option<u64>,
}

/// A spreadsheet's title and tabs, read with the fixed mask.
pub struct Book {
    pub title: Option<String>,
    pub tabs: Vec<Tab>,
}

/// The spreadsheet `id`, as the person: its title and its tabs.
pub async fn book(cx: &Cx<'_>, id: &str) -> Result<Book, Refusal> {
    let r = call(
        cx,
        GET_SPREADSHEET,
        json!({"spreadsheetId": id, "fields": MASK}),
    )
    .await?;
    let c = &r["content"];
    let tabs = c["sheets"]
        .as_array()
        .into_iter()
        .flatten()
        .take(TABS_MAX)
        .filter_map(|s| {
            let p = &s["properties"];
            // The name is kept whole: `insert` matches it, and it is
            // returned only made plain.
            let title = p["title"].as_str().filter(|t| valid_tab(t))?;
            Some(Tab {
                id: p["sheetId"]
                    .as_i64()
                    .filter(|n| (0..=i32::MAX as i64).contains(n))?,
                title: title.to_string(),
                rows: p["gridProperties"]["rowCount"].as_u64(),
                columns: p["gridProperties"]["columnCount"].as_u64(),
            })
        })
        .collect();
    Ok(Book {
        title: line(&c["properties"]["title"]),
        tabs,
    })
}

impl Book {
    /// As `get` returns it.
    pub fn mapped(&self, id: &str) -> Value {
        json!({
            "id": id,
            "title": self.title,
            "tabs": self.tabs.iter().map(|t| json!({
                "name": line(&json!(t.title)),
                "rows": t.rows,
                "columns": t.columns,
            })).collect::<Vec<_>>(),
        })
    }

    /// The tab named `name`, exactly.
    pub fn tab(&self, name: &str) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.title == name)
    }
}

/// One cell as a read returns it: text made plain and cut, a number or
/// true/false; anything else is empty.
fn cell(v: &Value) -> Value {
    match v {
        Value::String(s) => json!(cut(&strip_tags(s), CELL_MAX)),
        Value::Number(_) | Value::Bool(_) => v.clone(),
        _ => json!(""),
    }
}

/// The rows `get_values` gave, at most [`READ_CELLS`] cells: whole rows
/// only, and whether any were left out.
pub fn rows(r: &Value) -> (Vec<Value>, bool) {
    let mut out = vec![];
    let mut left = READ_CELLS;
    let all = r["values"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    for row in all {
        let row: Vec<Value> = row.as_array().into_iter().flatten().map(cell).collect();
        if row.len() > left {
            return (out, true);
        }
        left -= row.len();
        out.push(json!(row));
    }
    (out, false)
}

/// The range `id`'s cells stand in, as the person.
pub async fn values(cx: &Cx<'_>, id: &str, range: &str) -> Result<Value, Refusal> {
    call(cx, GET_VALUES, json!({"spreadsheetId": id, "range": range})).await
}

/// A range the server named, if it is shaped like one: returned so the
/// agent knows where an append landed.
pub fn named(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    let ok = s.chars().count() <= 200 && !s.chars().any(char::is_control);
    ok.then(|| cut(&strip_tags(s), 200))
}

/// A written cell as Google is given it.
pub fn written(c: &Cell) -> Value {
    match c {
        Cell::Bool(b) => json!(b),
        Cell::Number(n) => json!(n),
        Cell::Text(s) => json!(s),
    }
}

/// A written cell as the person reads it on the card.
pub fn shown(c: &Cell) -> String {
    match c {
        Cell::Bool(true) => "TRUE".into(),
        Cell::Bool(false) => "FALSE".into(),
        Cell::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{}", *n as i64),
        Cell::Number(n) => n.to_string(),
        Cell::Text(s) => s.clone(),
    }
}

/// Rows as the card shows them: a line a row, a bar between cells.
pub fn table(rows: &[Vec<String>]) -> String {
    rows.iter()
        .map(|r| r.join(" | "))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Read rows (as [`rows`] gave them) as the card shows them, cut.
pub fn standing(rows: &[Value]) -> String {
    let lines: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            r.as_array()
                .into_iter()
                .flatten()
                .map(|c| match c {
                    Value::String(s) => s.clone(),
                    Value::Bool(true) => "TRUE".into(),
                    Value::Bool(false) => "FALSE".into(),
                    other => other.to_string(),
                })
                .collect()
        })
        .collect();
    cut(&table(&lines), 2000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_is_parsed_and_written_back_with_its_tab_quoted() {
        // contracts/google-sheets-tools.md "Shapes"
        for (given, sent) in [
            ("a1", "A1"),
            (" B2:c10 ", "B2:C10"),
            ("A:C", "A:C"),
            ("2:5", "2:5"),
            ("a1:b", "A1:B"),
            ("Budget!A1:C3", "'Budget'!A1:C3"),
            ("Budget", "'Budget'"),
            ("Budget 2027!b2", "'Budget 2027'!B2"),
            ("'Budget 2027'!A:A", "'Budget 2027'!A:A"),
            ("It's ours!A1", "'It''s ours'!A1"),
            ("'It''s ours'!A1", "'It''s ours'!A1"),
            ("a!b!A1", "'a!b'!A1"),
            ("Årsregnskap", "'Årsregnskap'"),
        ] {
            assert_eq!(range(given).as_deref(), Some(sent), "{given}");
        }
        for bad in [
            "",
            "   ",
            "Budget!",
            "Budget!A1:",
            "Budget!A0",
            "Budget!A1:B2:C3",
            "Budget!ABCD1",
            "Budget!A12345678",
            "Budget!R1C1 x",
            "!A1",
            "two\nlines",
            "tab\u{0}!A1",
            &"x".repeat(101),
        ] {
            assert_eq!(range(bad), None, "{bad:?}");
        }
        assert_eq!(column("A"), Some(1));
        assert_eq!(column("z"), Some(26));
        assert_eq!(column("AA"), Some(27));
        assert_eq!(column(""), None);
        assert_eq!(column("A1"), None);
        assert!(valid_id("1dQ7kBudget2m9q") && !valid_id("short") && !valid_id("a/b/c/d/e/f"));
    }

    #[test]
    fn read_cells_are_made_plain_cut_and_bounded() {
        // FR-007
        let long = "x".repeat(CELL_MAX + 10);
        let r = json!({"values": [
            ["<b>Power</b>", 842.5, true, null, {"o": 1}, long],
            [],
            ["=SUM(A1)"],
        ]});
        let (got, cut_off) = rows(&r);
        assert!(!cut_off);
        assert_eq!(got[0][0], "Power");
        assert_eq!(got[0][1], 842.5);
        assert_eq!(got[0][2], true);
        assert_eq!(got[0][3], "");
        assert_eq!(got[0][4], "");
        assert_eq!(got[0][5].as_str().unwrap().chars().count(), CELL_MAX + 1);
        assert_eq!(got[1], json!([]));
        assert_eq!(got[2], json!(["=SUM(A1)"]));

        // Whole rows only, and it says so.
        let wide: Vec<Value> = (0..300).map(|n| json!(n)).collect();
        let many = json!({"values": vec![wide; 10]});
        let (got, cut_off) = rows(&many);
        assert!(cut_off);
        assert_eq!(got.len(), READ_CELLS / 300);
        // No values at all is no rows.
        assert_eq!(rows(&json!({"range": "A1"})), (vec![], false));

        assert_eq!(
            standing(&[json!(["Power", 842.5, true]), json!(["Water", 310])]),
            "Power | 842.5 | TRUE\nWater | 310"
        );
        assert_eq!(shown(&Cell::Number(310.0)), "310");
        assert_eq!(shown(&Cell::Number(0.5)), "0.5");
        assert_eq!(shown(&Cell::Bool(false)), "FALSE");
    }
}
