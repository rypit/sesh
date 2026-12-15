//! google_sheets' handlers: each checks its typed arguments, makes its
//! tool call through the seam and maps the result.
//!
//! A change is one bounded request: cells written to a range, rows
//! added after a table, a range emptied, a tab added, rows or columns
//! put in. None is a batch-update request an agent wrote (ADR 0047 d3).

use super::client;
use crate::core::cx::{Cx, Outcome, Refusal};
use crate::core::declare::{Described, Shows, Words};
use crate::core::input::{Cell, NoArgs};
use crate::core::seams::google_drive;
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

/// `get`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ById {
    /// The spreadsheet's id: as a Drive search gives it, or the long
    /// part of its link after `/d/`.
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
}

/// `read`'s and `clear`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct InRange {
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    /// The cells: `Budget!A1:C20`, `A1:C20` (the first tab), or a tab's
    /// name alone for all of it.
    #[schemars(length(min = 1, max = 200))]
    pub range: String,
}

/// `write`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Write {
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    /// Where the first cell goes, or the whole range: `Budget!B2`.
    #[schemars(length(min = 1, max = 200))]
    pub range: String,
    /// The rows, top to bottom; each a list of cells, left to right:
    /// text, a number or true/false. Empty text empties a cell.
    #[schemars(length(max = 500), inner(length(max = 26)))]
    pub rows: Vec<Vec<Cell>>,
    /// The cells are formulas (each starts with `=`), not values.
    pub formulas: Option<bool>,
}

/// `append`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Append {
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    /// The table to add to: a tab's name, or a range in it.
    #[schemars(length(min = 1, max = 200))]
    pub range: String,
    /// The rows to add after the table's last.
    #[schemars(length(max = 500), inner(length(max = 26)))]
    pub rows: Vec<Vec<Cell>>,
}

/// `add_tab`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddTab {
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    #[schemars(length(min = 1, max = 100))]
    pub name: String,
}

/// What `insert` puts in.
#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Rows,
    Columns,
}

/// `insert`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Insert {
    #[schemars(length(min = 1, max = 200))]
    pub id: String,
    /// The tab's name, as google_sheets.get gives it.
    #[schemars(length(min = 1, max = 100))]
    pub tab: String,
    pub what: What,
    /// They go in before this one: a row's number (`7`) or a column's
    /// letter (`C`).
    #[schemars(length(min = 1, max = 40))]
    pub before: String,
    /// How many (1 if left out).
    #[schemars(range(min = 1, max = 100))]
    pub count: Option<u64>,
}

const BAD_ID: Words = Words::new(
    "That is not a spreadsheet's id: it is the long part of its link after /d/, as a Drive search gives it.",
);
const BAD_RANGE: Words = Words::new(
    "That is not a range: give cells as Budget!A1:C20 or A1:C20, or a tab's name alone.",
);
const BAD_TAB: Words = Words::new("That is not a tab's name.");
const NO_TAB: Words = Words::new(
    "The spreadsheet has no tab of that name; google_sheets.get gives the names. Nothing was done.",
);
const NO_CELLS: Words = Words::new("There is nothing to write in that; nothing was done.");
const TOO_MANY: Words =
    Words::new("That is more than 500 cells; write it in parts. Nothing was done.");
const TOO_LONG: Words = Words::new("A cell holds more than 1,000 characters. Nothing was done.");
const RAGGED: Words = Words::new(
    "Every row must have the same number of cells (empty text for an empty one). Nothing was done.",
);
const NOT_FORMULAS: Words = Words::new(
    "With formulas, every cell is text starting with = or empty text. Nothing was done.",
);
const VALUE_FORMULA: Words = Words::new(
    "A value starts with =, which Google may read as a formula: write formulas with formulas true, which shows the person each one. Nothing was done.",
);
const REACHES_OUT: Words = Words::new(
    "That formula fetches from or sends to the web (IMPORTXML, IMPORTHTML, IMPORTDATA, IMPORTFEED, IMPORTRANGE or IMAGE), which could send the sheet's cells out when it opens. Nothing was done.",
);
const BAD_BEFORE: Words =
    Words::new("Say where: a row's number (7) for rows, a column's letter (C) for columns.");
const UNREADABLE: Words = Words::new("Google Sheets sent an answer that could not be read.");

fn id(s: &str) -> Result<(), Refusal> {
    if client::valid_id(s) {
        Ok(())
    } else {
        Err(Refusal::Invalid(BAD_ID))
    }
}

fn range(s: &str) -> Result<String, Refusal> {
    client::range(s).ok_or(Refusal::Invalid(BAD_RANGE))
}

/// Rows a change may write: some cells, bounded, every row one width.
fn checked(rows: &[Vec<Cell>]) -> Result<(), Refusal> {
    let width = rows.first().map_or(0, Vec::len);
    if width == 0 {
        return Err(Refusal::Invalid(NO_CELLS));
    }
    if rows.iter().any(|r| r.len() != width) {
        return Err(Refusal::Invalid(RAGGED));
    }
    if width > client::WRITE_COLUMNS || rows.len() * width > client::WRITE_CELLS {
        return Err(Refusal::Invalid(TOO_MANY));
    }
    let long = |c: &Cell| matches!(c, Cell::Text(t) if t.chars().count() > client::WRITE_CHARS);
    if rows.iter().flatten().any(long) {
        return Err(Refusal::Invalid(TOO_LONG));
    }
    Ok(())
}

/// The functions that fetch from the web when the sheet is open: a
/// formula with one can carry the sheet's cells out in its address
/// (threat model F18).
const OUTSIDE_FUNCTIONS: &[&str] = &[
    "IMPORTXML",
    "IMPORTHTML",
    "IMPORTDATA",
    "IMPORTFEED",
    "IMPORTRANGE",
    "IMAGE",
];

/// Whether a formula calls one of [`OUTSIDE_FUNCTIONS`], however it is
/// spaced or cased.
pub(super) fn reaches_out(formula: &str) -> bool {
    let squeezed: String = formula
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_uppercase)
        .collect();
    OUTSIDE_FUNCTIONS.iter().any(|f| {
        squeezed.match_indices(&format!("{f}(")).any(|(i, _)| {
            // A function name, not the end of a longer one (MYIMAGE).
            !squeezed[..i]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.')
        })
    })
}

/// Values carry no formula: a text cell starting with `=` is refused on
/// the values paths, whatever Google would make of it (F18).
fn plain_values(rows: &[Vec<Cell>]) -> Result<(), Refusal> {
    let formula = |c: &Cell| matches!(c, Cell::Text(t) if t.trim_start().starts_with('='));
    if rows.iter().flatten().any(formula) {
        return Err(Refusal::Invalid(VALUE_FORMULA));
    }
    Ok(())
}

fn grid(rows: &[Vec<Cell>]) -> Value {
    json!(
        rows.iter()
            .map(|r| r.iter().map(client::written).collect::<Vec<_>>())
            .collect::<Vec<_>>()
    )
}

pub fn get<'a>(cx: &'a mut Cx<'_>, a: ById) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        id(&a.id)?;
        let book = client::book(cx, &a.id).await?;
        Ok(Outcome::result(book.mapped(&a.id)))
    })
}

pub fn read<'a>(cx: &'a mut Cx<'_>, a: InRange) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        id(&a.id)?;
        let range = range(&a.range)?;
        let r = client::values(cx, &a.id, &range).await?;
        let (rows, cut) = client::rows(&r);
        Ok(Outcome::result(json!({
            "id": a.id,
            "range": client::named(&r["range"]),
            "rows": rows,
            "cut": cut,
        })))
    })
}

pub fn status<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let s = cx.grant().status().await?;
        // The server lists its tools to anyone; when it can't be asked,
        // the rest is still said.
        let (listed, missing) = match client::missing(cx).await {
            Ok(m) => (true, m),
            Err(_) => (false, vec![]),
        };
        Ok(Outcome::result(json!({
            "client": s.client,
            "connected": s.connected,
            "server": listed,
            "missing": missing,
        })))
    })
}

/// The row every change's card starts with: the spreadsheet as Google
/// names it, never as the call does. Read as the person.
/// The file's title and who owns it, the first two rows of every
/// change card (specs/087).
async fn titled(cx: &Cx<'_>, id: &str) -> Result<(client::Book, [Described; 2]), Refusal> {
    self::id(id)?;
    let book = client::book(cx, id).await?;
    let row = Described {
        label: Words::new("Spreadsheet"),
        value: book.title.clone().unwrap_or_default(),
        kind: Shows::Line,
    };
    Ok((book, [row, google_drive::owner_row(cx, id).await?]))
}

/// What stands in `range` now, as the card shows it.
async fn there_now(cx: &Cx<'_>, id: &str, range: &str) -> Result<Described, Refusal> {
    let r = client::values(cx, id, range).await?;
    let (rows, _) = client::rows(&r);
    let text = client::standing(&rows);
    Ok(Described {
        label: Words::new("There now"),
        value: if text.trim().is_empty() {
            "(empty)".into()
        } else {
            text
        },
        kind: Shows::Quote,
    })
}

fn cells_row(rows: &[Vec<Cell>]) -> Described {
    let lines: Vec<Vec<String>> = rows
        .iter()
        .map(|r| r.iter().map(client::shown).collect())
        .collect();
    Described {
        label: Words::new("Cells"),
        value: client::table(&lines),
        kind: Shows::Quote,
    }
}

/// The tool and arguments of a write.
fn writing(a: &Write) -> Result<(&'static str, Value), Refusal> {
    id(&a.id)?;
    let range = range(&a.range)?;
    checked(&a.rows)?;
    if a.formulas == Some(true) {
        let formula = |c: &Cell| matches!(c, Cell::Text(t) if t.is_empty() || t.starts_with('='));
        if !a.rows.iter().flatten().all(formula) {
            return Err(Refusal::Invalid(NOT_FORMULAS));
        }
        let outside = |c: &Cell| matches!(c, Cell::Text(t) if reaches_out(t));
        if a.rows.iter().flatten().any(outside) {
            return Err(Refusal::Invalid(REACHES_OUT));
        }
        return Ok((
            client::UPDATE_FORMULAS,
            json!({"spreadsheetId": a.id, "range": range, "formulas": grid(&a.rows)}),
        ));
    }
    plain_values(&a.rows)?;
    Ok((
        client::UPDATE_VALUES,
        json!({"spreadsheetId": a.id, "range": range, "values": grid(&a.rows)}),
    ))
}

pub fn check_write<'a>(_: &'a mut Cx<'_>, a: Write) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { writing(&a).map(|_| ()) })
}

pub fn about_write<'a>(
    cx: &'a mut Cx<'_>,
    a: Write,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let (_, args) = writing(&a)?;
        let (_, [title, owner]) = titled(cx, &a.id).await?;
        let range = args["range"].as_str().unwrap_or_default();
        let now = there_now(cx, &a.id, range).await?;
        Ok(vec![title, owner, cells_row(&a.rows), now])
    })
}

pub fn write<'a>(cx: &'a mut Cx<'_>, a: Write) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let (tool, args) = writing(&a)?;
        let r = client::call(cx, tool, args).await?;
        let c = &r["content"];
        Ok(Outcome::result(json!({
            "written": a.id,
            "range": client::named(&c["updatedRange"]),
            "cells": c["updatedCells"].as_u64(),
        })))
    })
}

fn appending(a: &Append) -> Result<Value, Refusal> {
    id(&a.id)?;
    let range = range(&a.range)?;
    checked(&a.rows)?;
    plain_values(&a.rows)?;
    Ok(json!({"spreadsheetId": a.id, "range": range, "values": grid(&a.rows)}))
}

pub fn check_append<'a>(_: &'a mut Cx<'_>, a: Append) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { appending(&a).map(|_| ()) })
}

pub fn about_append<'a>(
    cx: &'a mut Cx<'_>,
    a: Append,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        appending(&a)?;
        let (_, [title, owner]) = titled(cx, &a.id).await?;
        Ok(vec![title, owner, cells_row(&a.rows)])
    })
}

pub fn append<'a>(cx: &'a mut Cx<'_>, a: Append) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let r = client::call(cx, client::APPEND_VALUES, appending(&a)?).await?;
        let u = &r["content"]["updates"];
        Ok(Outcome::result(json!({
            "appended": a.id,
            "range": client::named(&u["updatedRange"]),
            "cells": u["updatedCells"].as_u64(),
        })))
    })
}

fn clearing(a: &InRange) -> Result<Value, Refusal> {
    id(&a.id)?;
    Ok(json!({"spreadsheetId": a.id, "ranges": [range(&a.range)?]}))
}

pub fn check_clear<'a>(_: &'a mut Cx<'_>, a: InRange) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { clearing(&a).map(|_| ()) })
}

pub fn about_clear<'a>(
    cx: &'a mut Cx<'_>,
    a: InRange,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let args = clearing(&a)?;
        let (_, [title, owner]) = titled(cx, &a.id).await?;
        let range = args["ranges"][0].as_str().unwrap_or_default();
        let now = there_now(cx, &a.id, range).await?;
        Ok(vec![title, owner, now])
    })
}

pub fn clear<'a>(cx: &'a mut Cx<'_>, a: InRange) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let r = client::call(cx, client::BATCH_CLEAR_VALUES, clearing(&a)?).await?;
        Ok(Outcome::result(json!({
            "cleared": a.id,
            "range": client::named(&r["content"]["clearedRanges"][0]),
        })))
    })
}

fn adding(a: &AddTab) -> Result<Value, Refusal> {
    id(&a.id)?;
    let name = a.name.trim();
    if !client::valid_tab(name) {
        return Err(Refusal::Invalid(BAD_TAB));
    }
    Ok(json!({
        "spreadsheetId": a.id,
        "requests": [{"addSheet": {"properties": {"title": name}}}],
    }))
}

pub fn check_add_tab<'a>(_: &'a mut Cx<'_>, a: AddTab) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { adding(&a).map(|_| ()) })
}

pub fn about_add_tab<'a>(
    cx: &'a mut Cx<'_>,
    a: AddTab,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        adding(&a)?;
        Ok(Vec::from(titled(cx, &a.id).await?.1))
    })
}

pub fn add_tab<'a>(cx: &'a mut Cx<'_>, a: AddTab) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let args = adding(&a)?;
        let name = args["requests"][0]["addSheet"]["properties"]["title"].clone();
        let r = client::call(cx, client::UPDATE_SPREADSHEET, args).await?;
        if !r["content"]["replies"].is_array() {
            return Err(Refusal::Outside(UNREADABLE));
        }
        Ok(Outcome::result(json!({"added": a.id, "tab": name})))
    })
}

/// Where an insert starts, from 0, and how many.
fn inserting(a: &Insert) -> Result<(u64, u64), Refusal> {
    id(&a.id)?;
    if !client::valid_tab(&a.tab) {
        return Err(Refusal::Invalid(BAD_TAB));
    }
    let before = a.before.trim();
    let at = match a.what {
        What::Rows => before
            .parse::<u64>()
            .ok()
            .filter(|n| (1..=5_000_000).contains(n)),
        What::Columns => client::column(before),
    }
    .ok_or(Refusal::Invalid(BAD_BEFORE))?;
    Ok((at - 1, a.count.unwrap_or(1)))
}

pub fn check_insert<'a>(_: &'a mut Cx<'_>, a: Insert) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move { inserting(&a).map(|_| ()) })
}

/// The card names the spreadsheet, and is drawn only for a tab it has.
pub fn about_insert<'a>(
    cx: &'a mut Cx<'_>,
    a: Insert,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        inserting(&a)?;
        let (book, [title, owner]) = titled(cx, &a.id).await?;
        book.tab(&a.tab).ok_or(Refusal::Invalid(NO_TAB))?;
        Ok(vec![title, owner])
    })
}

pub fn insert<'a>(cx: &'a mut Cx<'_>, a: Insert) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let (start, count) = inserting(&a)?;
        let book = client::book(cx, &a.id).await?;
        let tab = book.tab(&a.tab).ok_or(Refusal::Invalid(NO_TAB))?;
        client::call(
            cx,
            client::INSERT_DIMENSION,
            json!({
                "spreadsheetId": a.id,
                "sheetId": tab.id,
                "dimension": match a.what {
                    What::Rows => "ROWS",
                    What::Columns => "COLUMNS",
                },
                "startIndex": start,
                "endIndex": start + count,
                "inheritFromBefore": start > 0,
            }),
        )
        .await?;
        Ok(Outcome::result(json!({"inserted": a.id, "count": count})))
    })
}
