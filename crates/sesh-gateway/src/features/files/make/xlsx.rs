//! A spreadsheet (.xlsx) from tables (specs/028 FR-007), written here:
//! a ZIP of a few fixed XML parts. Nothing an agent supplies is ever a
//! formula, a link, a name or a style: a cell is a number, true or
//! false, or text, and text is written as an inline string, which a
//! spreadsheet program shows as it is whatever it starts with.

use std::fmt::Write as _;

/// One cell: what the agent's JSON value becomes.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Empty,
    Number(f64),
    Bool(bool),
    Text(String),
}

pub struct Sheet {
    pub title: String,
    pub rows: Vec<Vec<Cell>>,
}

/// The most a spreadsheet program takes in one cell.
pub const CELL_CHARS: usize = 32_767;
pub const MAX_SHEETS: usize = 20;
pub const MAX_COLS: usize = 200;
pub const MAX_ROWS: usize = 20_000;

/// A sheet's name as a spreadsheet program accepts it: one line, none of
/// `[]:*?/\`, at most 31 characters, not empty, not ending in `'`.
pub fn sheet_name(title: &str, n: usize) -> String {
    let cleaned: String = title
        .chars()
        .filter(|c| !c.is_control() && !"[]:*?/\\".contains(*c))
        .take(31)
        .collect();
    let cleaned = cleaned.trim().trim_matches('\'').to_string();
    if cleaned.is_empty() {
        format!("Sheet{}", n + 1)
    } else {
        cleaned
    }
}

/// Text for XML: escaped, and without the characters XML 1.0 can't hold.
fn xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' => out.push(c),
            '\r' => {}
            c if (c as u32) < 0x20 || matches!(c as u32, 0xFFFE | 0xFFFF) => {}
            c => out.push(c),
        }
    }
    out
}

/// A column's letters: 0 is A, 26 is AA.
fn column(mut n: usize) -> String {
    let mut s = vec![];
    loop {
        s.push(b'A' + (n % 26) as u8);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

fn sheet_xml(rows: &[Vec<Cell>]) -> String {
    let mut x = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>",
    );
    for (r, row) in rows.iter().enumerate() {
        let _ = write!(x, "<row r=\"{}\">", r + 1);
        for (c, cell) in row.iter().enumerate() {
            let at = format!("{}{}", column(c), r + 1);
            match cell {
                Cell::Empty => {}
                Cell::Number(n) if n.is_finite() => {
                    let _ = write!(x, "<c r=\"{at}\"><v>{n}</v></c>");
                }
                // Not a number a cell can hold: shown as text.
                Cell::Number(n) => {
                    let _ = write!(x, "<c r=\"{at}\" t=\"inlineStr\"><is><t>{n}</t></is></c>");
                }
                Cell::Bool(b) => {
                    let _ = write!(x, "<c r=\"{at}\" t=\"b\"><v>{}</v></c>", u8::from(*b));
                }
                Cell::Text(t) => {
                    let t: String = t.chars().take(CELL_CHARS).collect();
                    let _ = write!(
                        x,
                        "<c r=\"{at}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                        xml(&t)
                    );
                }
            }
        }
        x.push_str("</row>");
    }
    x.push_str("</sheetData></worksheet>");
    x
}

/// The workbook's bytes. `sheets` is within the limits (the caller
/// checks them and says which was passed).
pub fn write(sheets: &[Sheet]) -> Vec<u8> {
    const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const PKG: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    let mut types = format!(
        "{head}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>"
    );
    let mut book = format!("{head}<workbook xmlns=\"{MAIN}\" xmlns:r=\"{REL}\"><sheets>");
    let mut rels = format!("{head}<Relationships xmlns=\"{PKG}\">");
    let mut names: Vec<String> = vec![];
    let mut parts: Vec<(String, String)> = vec![];
    for (i, s) in sheets.iter().enumerate() {
        let n = i + 1;
        // Two sheets can't share a name, whatever their case.
        let mut name = sheet_name(&s.title, i);
        if names.iter().any(|x| x.eq_ignore_ascii_case(&name)) {
            name = format!("Sheet{n}");
        }
        names.push(name.clone());
        let _ = write!(
            types,
            "<Override PartName=\"/xl/worksheets/sheet{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        );
        let _ = write!(
            book,
            "<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>",
            xml(&name)
        );
        let _ = write!(
            rels,
            "<Relationship Id=\"rId{n}\" Type=\"{REL}/worksheet\" Target=\"worksheets/sheet{n}.xml\"/>"
        );
        parts.push((format!("xl/worksheets/sheet{n}.xml"), sheet_xml(&s.rows)));
    }
    types.push_str("</Types>");
    book.push_str("</sheets></workbook>");
    rels.push_str("</Relationships>");
    let root = format!(
        "{head}<Relationships xmlns=\"{PKG}\"><Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>"
    );
    let mut files = vec![
        ("[Content_Types].xml".to_string(), types),
        ("_rels/.rels".to_string(), root),
        ("xl/workbook.xml".to_string(), book),
        ("xl/_rels/workbook.xml.rels".to_string(), rels),
    ];
    files.extend(parts);
    zip(&files)
}

/// A ZIP archive of `files`, deflated. No dates, no extra fields.
fn zip(files: &[(String, String)]) -> Vec<u8> {
    use flate2::{Compression, write::DeflateEncoder};
    use std::io::Write;
    let mut out: Vec<u8> = vec![];
    let mut central: Vec<u8> = vec![];
    let le16 = |n: usize| (n as u16).to_le_bytes();
    let le32 = |n: usize| (n as u32).to_le_bytes();
    for (name, body) in files {
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
        // Writing to a Vec doesn't fail.
        let _ = enc.write_all(body.as_bytes());
        let packed = enc.finish().unwrap_or_default();
        let crc = crc32fast::hash(body.as_bytes());
        let at = out.len();
        // Version 2.0, UTF-8 names, deflate, 1980-01-01.
        let mut common: Vec<u8> = vec![];
        common.extend([20, 0, 0, 8, 8, 0, 0, 0, 0x21, 0]);
        common.extend(crc.to_le_bytes());
        common.extend(le32(packed.len()));
        common.extend(le32(body.len()));
        common.extend(le16(name.len()));
        common.extend([0, 0]);
        out.extend(b"PK\x03\x04");
        out.extend(&common);
        out.extend(name.as_bytes());
        out.extend(&packed);
        central.extend(b"PK\x01\x02");
        central.extend([20, 0]);
        central.extend(&common);
        // No comment, disk 0, no attributes.
        central.extend([0u8; 10]);
        central.extend(le32(at));
        central.extend(name.as_bytes());
    }
    let start = out.len();
    out.extend(&central);
    out.extend(b"PK\x05\x06");
    out.extend([0, 0, 0, 0]);
    out.extend(le16(files.len()));
    out.extend(le16(files.len()));
    out.extend(le32(central.len()));
    out.extend(le32(start));
    out.extend([0, 0]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The stored text of every part, by name.
    pub(crate) fn unzip(bytes: &[u8]) -> Vec<(String, String)> {
        use std::io::Read;
        let mut out = vec![];
        let mut at = 0;
        while bytes[at..].starts_with(b"PK\x03\x04") {
            let n = |o: usize, len: usize| {
                bytes[at + o..at + o + len]
                    .iter()
                    .rev()
                    .fold(0usize, |a, b| a << 8 | usize::from(*b))
            };
            let (packed, name_len) = (n(18, 4), n(26, 2));
            let name = String::from_utf8(bytes[at + 30..at + 30 + name_len].to_vec()).unwrap();
            let data = &bytes[at + 30 + name_len..at + 30 + name_len + packed];
            let mut text = String::new();
            flate2::read::DeflateDecoder::new(data)
                .read_to_string(&mut text)
                .unwrap();
            assert_eq!(
                crc32fast::hash(text.as_bytes()) as usize,
                n(14, 4),
                "{name}"
            );
            assert_eq!(text.len(), n(22, 4), "{name}");
            out.push((name, text));
            at += 30 + name_len + packed;
        }
        assert!(
            bytes[at..].starts_with(b"PK\x01\x02"),
            "the directory follows"
        );
        out
    }

    fn t(s: &str) -> Cell {
        Cell::Text(s.into())
    }

    #[test]
    fn a_workbook_holds_its_sheets_and_nothing_a_program_would_run() {
        // specs/028 FR-007, US2 scenario 6.
        let sheets = [
            Sheet {
                title: "Energy 2026".into(),
                rows: vec![
                    vec![t("Month"), t("kWh"), t("Paid")],
                    vec![t("January"), Cell::Number(412.5), Cell::Bool(true)],
                    vec![t("=SUM(B2:B9)"), t("+1+1"), t("-2"), t("@cmd"), Cell::Empty],
                    vec![t("a<b & \"c\"\u{1}\r\nnext")],
                ],
            },
            Sheet {
                title: "a/b:c*?[x]".into(),
                rows: vec![],
            },
            Sheet {
                title: "energy 2026".into(),
                rows: vec![vec![Cell::Number(f64::NAN)]],
            },
        ];
        let parts = unzip(&write(&sheets));
        let names: Vec<&str> = parts.iter().map(|p| p.0.as_str()).collect();
        assert_eq!(
            names,
            [
                "[Content_Types].xml",
                "_rels/.rels",
                "xl/workbook.xml",
                "xl/_rels/workbook.xml.rels",
                "xl/worksheets/sheet1.xml",
                "xl/worksheets/sheet2.xml",
                "xl/worksheets/sheet3.xml"
            ]
        );
        let part = |n: &str| parts.iter().find(|p| p.0 == n).unwrap().1.clone();
        let book = part("xl/workbook.xml");
        assert!(book.contains("name=\"Energy 2026\""), "{book}");
        assert!(book.contains("name=\"abcx\""), "{book}");
        assert!(
            book.contains("name=\"Sheet3\""),
            "a name is used once: {book}"
        );
        let one = part("xl/worksheets/sheet1.xml");
        assert!(one.contains("<c r=\"B2\"><v>412.5</v></c>"), "{one}");
        assert!(one.contains("<c r=\"C2\" t=\"b\"><v>1</v></c>"), "{one}");
        // Formula-shaped text is text.
        for cell in ["=SUM(B2:B9)", "+1+1", "-2", "@cmd"] {
            assert!(
                one.contains(&format!(
                    "t=\"inlineStr\"><is><t xml:space=\"preserve\">{cell}</t>"
                )),
                "{cell}: {one}"
            );
        }
        assert!(one.contains("a&lt;b &amp; &quot;c&quot;\nnext"), "{one}");
        assert!(part("xl/worksheets/sheet3.xml").contains("t=\"inlineStr\"><is><t>NaN</t>"));
        // No part holds a formula, a link, a macro, a connection or
        // anything outside the workbook.
        for (name, text) in &parts {
            for bad in [
                "<f>",
                "<f ",
                "hyperlink",
                "vbaProject",
                "externalLink",
                "connections",
                "TargetMode",
                "oleObject",
                "definedName",
                "http://evil",
            ] {
                assert!(!text.contains(bad), "{name} holds {bad}");
            }
        }
        assert_eq!(parts.len(), 7);
    }

    #[test]
    fn columns_and_sheet_names() {
        assert_eq!(
            [0, 25, 26, 27, 51, 52, 701, 702].map(column),
            ["A", "Z", "AA", "AB", "AZ", "BA", "ZZ", "AAA"]
        );
        assert_eq!(sheet_name("  ", 0), "Sheet1");
        assert_eq!(sheet_name("'x'", 0), "x");
        assert_eq!(sheet_name(&"é".repeat(40), 2).chars().count(), 31);
    }
}
