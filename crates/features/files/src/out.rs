//! Files an agent makes (specs/028 slice 2 and 3, FR-007): their names,
//! and the documents the gateway writes from an agent's plain content.
//! The agent supplies text, lists and tables, never a document's bytes
//! (L-FIL-017).

use super::make::{pdf, xlsx};
use schemars::JsonSchema;
use serde::Deserialize;
use sesh_gateway_core::cards::model::words::Slot;
use sesh_gateway_core::declare::Words;
use sesh_gateway_core::input::Cell;

/// The kinds of plain file an agent may write, by extension.
const PLAIN: [(&str, &str); 3] = [
    (".txt", "text/plain"),
    (".md", "text/markdown"),
    (".csv", "text/csv"),
];

pub const PDF: &str = "application/pdf";
pub const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// The kinds of document the gateway makes, by extension.
const MADE: [(&str, &str); 2] = [(".pdf", PDF), (".xlsx", XLSX)];

pub const NO_NAME: Words = Words::new("A file needs a name; nothing was made.");
pub const NOT_PLAIN: Words =
    Words::new("A plain file's name ends in .txt, .md or .csv; nothing was made.");
pub const NOT_MADE: Words =
    Words::new("A made document's name ends in .pdf or .xlsx; nothing was made.");
const NO_CONTENT: Words = Words::new(
    "A PDF needs `content`: a list of {heading}, {text}, {list} or {table}; nothing was made.",
);
const BAD_PART: Words = Words::new(
    "Each part of `content` is one of {heading}, {text}, {list} or {table}; nothing was made.",
);
const NO_SHEETS: Words =
    Words::new("A spreadsheet needs `sheets`: a list of {title, rows}; nothing was made.");
const NOT_SET: Words = Words::new(
    "A PDF made here holds Latin, Greek and Cyrillic text; this content has characters it can't \
set. Use a plain file or a spreadsheet for them. Nothing was made.",
);
const COLUMNS: &str = "A table in a PDF has at most {} columns; make a spreadsheet for a wider one. Nothing was made.";
const PAGES: &str = "That is more than a PDF's {} pages; nothing was made.";
const NOT_WRITTEN: Words = Words::new("The document couldn't be written; nothing was made.");
const SHEET_SIZE: &str = "A sheet has at most {} rows and {} columns; nothing was made.";

/// `files.make`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Make {
    /// The file's name: it ends in .pdf or .xlsx.
    #[schemars(length(min = 1, max = 120))]
    pub filename: String,
    #[schemars(length(max = 200))]
    pub title: Option<String>,
    /// A PDF's parts, in order (Latin, Greek and Cyrillic text).
    #[schemars(length(max = 2000))]
    pub content: Option<Vec<Part>>,
    /// A spreadsheet's sheets.
    #[schemars(length(max = 20))]
    pub sheets: Option<Vec<SheetIn>>,
}

/// One part of a PDF: exactly one of heading, text, list and table.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// A heading, at `level` 1 to 3.
    #[schemars(length(max = 300))]
    pub heading: Option<String>,
    #[schemars(range(min = 1, max = 3))]
    pub level: Option<u8>,
    /// A paragraph.
    #[schemars(length(max = 16_777_216))]
    pub text: Option<String>,
    /// A list's items.
    #[schemars(length(max = 2000))]
    pub list: Option<Vec<Cell>>,
    /// A table's rows (at most 8 columns).
    #[schemars(length(max = 5000), inner(length(max = 200)))]
    pub table: Option<Vec<Vec<Cell>>>,
}

/// One sheet of a spreadsheet.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SheetIn {
    #[schemars(length(max = 100))]
    pub title: Option<String>,
    /// Its rows; a cell is text, a number or true/false. Text is never a
    /// formula.
    #[schemars(length(max = 20000), inner(length(max = 200)))]
    pub rows: Vec<Vec<Cell>>,
}

impl Make {
    /// How much content the agent sent, in bytes of text (a number or
    /// true/false counts as eight).
    pub fn size(&self) -> usize {
        let cell = |c: &Cell| match c {
            Cell::Text(t) => t.len(),
            _ => 8,
        };
        let cells = |r: &[Vec<Cell>]| r.iter().flatten().map(cell).sum::<usize>();
        let parts: usize = self
            .content
            .iter()
            .flatten()
            .map(|p| {
                p.heading.as_ref().map_or(0, String::len)
                    + p.text.as_ref().map_or(0, String::len)
                    + p.list.iter().flatten().map(cell).sum::<usize>()
                    + p.table.as_deref().map_or(0, cells)
            })
            .sum();
        let sheets: usize = self
            .sheets
            .iter()
            .flatten()
            .map(|s| s.title.as_ref().map_or(0, String::len) + cells(&s.rows))
            .sum();
        self.filename.len() + self.title.as_ref().map_or(0, String::len) + parts + sheets
    }
}

/// A name an agent gives, as one line with no path, and its kind among
/// `kinds` by its extension: `Err(NO_NAME)` for no name at all, `Ok(None)`
/// for another extension.
fn named(
    name: &str,
    kinds: &[(&'static str, &'static str)],
) -> Result<Option<(String, &'static str)>, Words> {
    let n = super::line(name, 120);
    let n = n
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim_matches('.')
        .trim()
        .to_string();
    if n.is_empty() {
        return Err(NO_NAME);
    }
    let lower = n.to_lowercase();
    Ok(kinds
        .iter()
        .find(|(ext, _)| lower.ends_with(ext) && lower.len() > ext.len())
        .map(|(_, kind)| (n.clone(), *kind)))
}

/// A plain file's name and kind (L-FIL-011): a path is reduced to its
/// last part.
pub fn plain_name(name: &str) -> Result<(String, &'static str), Words> {
    named(name, &PLAIN)?.ok_or(NOT_PLAIN)
}

/// A made document's name and kind.
pub fn made_name(name: &str) -> Result<(String, &'static str), Words> {
    named(name, &MADE)?.ok_or(NOT_MADE)
}

/// One cell or item as text: a string as it is, a number or true/false
/// as written.
fn plain(c: &Cell) -> String {
    match c {
        Cell::Text(s) => s.clone(),
        Cell::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => format!("{}", *n as i64),
        Cell::Number(n) => n.to_string(),
        Cell::Bool(b) => b.to_string(),
    }
}

/// The writer's refusal in the gateway's fixed words.
fn refused(e: String) -> Words {
    if e == pdf::NOT_SET {
        NOT_SET
    } else if e.contains("columns") {
        Words::fill(COLUMNS, vec![Slot::Num(pdf::MAX_COLUMNS as i64)])
    } else if e.contains("pages") {
        Words::fill(PAGES, vec![Slot::Num(pdf::MAX_PAGES as i64)])
    } else {
        NOT_WRITTEN
    }
}

/// The PDF `m` describes, and its text for reading and search.
pub fn pdf_of(m: &Make) -> Result<(Vec<u8>, String), Words> {
    use pdf::{Block, Doc};
    let title = m.title.clone().unwrap_or_default();
    let mut blocks = vec![];
    let mut text = title.clone();
    for p in m.content.as_deref().unwrap_or(&[]) {
        let block = match (&p.heading, &p.text, &p.list, &p.table) {
            (Some(h), None, None, None) => {
                Block::Heading(p.level.unwrap_or(1).clamp(1, 3), h.clone())
            }
            (None, Some(t), None, None) => Block::Text(t.clone()),
            (None, None, Some(l), None) => Block::List(l.iter().map(plain).collect()),
            (None, None, None, Some(rows)) => {
                Block::Table(rows.iter().map(|r| r.iter().map(plain).collect()).collect())
            }
            _ => return Err(BAD_PART),
        };
        text.push_str("\n\n");
        match &block {
            Block::Heading(_, t) | Block::Text(t) => text.push_str(t),
            Block::List(items) => text.push_str(&items.join("\n")),
            Block::Table(rows) => text.push_str(
                &rows
                    .iter()
                    .map(|r| r.join("\t"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
        }
        blocks.push(block);
    }
    if blocks.is_empty() {
        return Err(NO_CONTENT);
    }
    let bytes = pdf::write(&Doc { title, blocks }).map_err(refused)?;
    Ok((bytes, text))
}

/// The spreadsheet `m` describes, and its text.
pub fn xlsx_of(m: &Make) -> Result<(Vec<u8>, String), Words> {
    use xlsx::{MAX_COLS, MAX_ROWS, MAX_SHEETS, Sheet};
    let given = m.sheets.as_deref().unwrap_or(&[]);
    if given.is_empty() || given.len() > MAX_SHEETS {
        return Err(NO_SHEETS);
    }
    let mut sheets = vec![];
    let mut text = String::new();
    for s in given {
        if s.rows.len() > MAX_ROWS || s.rows.iter().any(|r| r.len() > MAX_COLS) {
            return Err(Words::fill(
                SHEET_SIZE,
                vec![Slot::Num(MAX_ROWS as i64), Slot::Num(MAX_COLS as i64)],
            ));
        }
        let title = s.title.clone().unwrap_or_default();
        text.push_str(&title);
        text.push('\n');
        for r in &s.rows {
            text.push_str(&r.iter().map(plain).collect::<Vec<_>>().join("\t"));
            text.push('\n');
        }
        text.push('\n');
        sheets.push(Sheet {
            title,
            rows: s
                .rows
                .iter()
                .map(|r| {
                    r.iter()
                        .map(|c| match c {
                            Cell::Number(n) => xlsx::Cell::Number(*n),
                            Cell::Bool(b) => xlsx::Cell::Bool(*b),
                            // Text is text, whatever it starts with.
                            Cell::Text(t) if !t.is_empty() => xlsx::Cell::Text(t.clone()),
                            Cell::Text(_) => xlsx::Cell::Empty,
                        })
                        .collect()
                })
                .collect(),
        });
    }
    Ok((xlsx::write(&sheets), text))
}
