//! A PDF from plain structure (specs/028 FR-007): a title, headings,
//! paragraphs, lists and tables, set in one embedded font on A4 pages.
//! The writer puts text and ruled lines on a page and nothing else: no
//! link, action, script, form, attachment or image exists in what it
//! writes, whatever the content says.

use super::font::{self, Font};
use pdf_writer::types::{CidFontType, FontFlags, SystemInfo, UnicodeCmap};
use pdf_writer::{Content, Filter, Finish, Name, Pdf, Rect, Ref, Str, TextStr};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// A heading and its level, 1 to 3.
    Heading(u8, String),
    Text(String),
    List(Vec<String>),
    Table(Vec<Vec<String>>),
}

pub struct Doc {
    pub title: String,
    pub blocks: Vec<Block>,
}

pub const MAX_PAGES: usize = 200;
pub const MAX_COLUMNS: usize = 8;

const PAGE: (f32, f32) = (595.0, 842.0);
const MARGIN: f32 = 56.0;
const BODY: f32 = 11.0;
const CELL: f32 = 9.5;
const PAD: f32 = 4.0;
/// The most lines one table cell is given.
const CELL_LINES: usize = 40;

pub const NOT_SET: &str = "a PDF made here holds Latin, Greek and Cyrillic text; this content has characters it can't set. Use a plain file or a spreadsheet for them";

struct Writer {
    font: &'static Font,
    pages: Vec<Content>,
    y: f32,
    /// Each glyph used, and a character it stands for.
    used: BTreeMap<u16, char>,
}

/// Text as the writer sets it: tabs as spaces, no control or direction
/// characters.
fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .filter(|c| *c == '\n' || !c.is_control())
        .filter(
            |c| !matches!(*c as u32, 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2069 | 0xFEFF),
        )
        .collect()
}

impl Writer {
    fn width(&self, s: &str, size: f32) -> Result<f32, String> {
        let mut w = 0.0;
        for c in s.chars() {
            w += self.font.advance(self.font.glyph(c).ok_or(NOT_SET)?);
        }
        Ok(w * size / 1000.0)
    }

    /// `text` in lines no wider than `width`, broken at spaces, or
    /// inside a word that is wider than a line by itself.
    fn wrap(&self, text: &str, size: f32, width: f32) -> Result<Vec<String>, String> {
        let mut lines = vec![];
        for para in clean(text).split('\n') {
            let mut line = String::new();
            let mut wide = 0.0;
            let space = self.width(" ", size)?;
            for word in para.split(' ').filter(|w| !w.is_empty()) {
                let w = self.width(word, size)?;
                if line.is_empty() && w <= width {
                    line.push_str(word);
                    wide = w;
                    continue;
                }
                if !line.is_empty() && wide + space + w <= width {
                    line.push(' ');
                    line.push_str(word);
                    wide += space + w;
                    continue;
                }
                if !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                }
                if w <= width {
                    line.push_str(word);
                    wide = w;
                    continue;
                }
                // A word wider than the line is cut where it must be.
                wide = 0.0;
                for c in word.chars() {
                    let cw = self.width(c.encode_utf8(&mut [0; 4]), size)?;
                    if wide + cw > width && !line.is_empty() {
                        lines.push(std::mem::take(&mut line));
                        wide = 0.0;
                    }
                    line.push(c);
                    wide += cw;
                }
            }
            lines.push(line);
        }
        Ok(lines)
    }

    fn page(&mut self) -> Result<&mut Content, String> {
        if self.pages.is_empty() {
            self.new_page()?;
        }
        self.pages.last_mut().ok_or_else(|| "no page".to_string())
    }

    fn new_page(&mut self) -> Result<(), String> {
        if self.pages.len() >= MAX_PAGES {
            return Err(format!("that is more than a PDF's {MAX_PAGES} pages"));
        }
        self.pages.push(Content::new());
        self.y = PAGE.1 - MARGIN;
        Ok(())
    }

    /// Makes room for `height` more, on a new page if it must.
    fn room(&mut self, height: f32) -> Result<(), String> {
        if self.pages.is_empty() || self.y - height < MARGIN {
            self.new_page()?;
        }
        Ok(())
    }

    /// One line of text with its baseline at (`x`, `y`).
    fn show(&mut self, x: f32, y: f32, size: f32, line: &str) -> Result<(), String> {
        let mut codes = Vec::with_capacity(line.len() * 2);
        for c in line.chars() {
            let g = self.font.glyph(c).ok_or(NOT_SET)?;
            self.used.entry(g).or_insert(c);
            codes.extend(g.to_be_bytes());
        }
        if codes.is_empty() {
            return Ok(());
        }
        let page = self.page()?;
        page.begin_text();
        page.set_font(Name(b"F1"), size);
        page.set_text_matrix([1.0, 0.0, 0.0, 1.0, x, y]);
        page.show(Str(&codes));
        page.end_text();
        Ok(())
    }

    /// Wrapped text from `x`, `width` wide, moving down the page.
    fn lines(&mut self, x: f32, width: f32, size: f32, text: &str) -> Result<(), String> {
        let lead = size * 1.4;
        for line in self.wrap(text, size, width)? {
            self.room(lead)?;
            self.y -= lead;
            self.show(x, self.y, size, &line)?;
        }
        Ok(())
    }

    fn table(&mut self, rows: &[Vec<String>]) -> Result<(), String> {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return Ok(());
        }
        if columns > MAX_COLUMNS {
            return Err(format!(
                "a table in a PDF has at most {MAX_COLUMNS} columns; make a spreadsheet for a wider one"
            ));
        }
        let full = PAGE.0 - 2.0 * MARGIN;
        let wide = full / columns as f32;
        let lead = CELL * 1.3;
        for row in rows {
            let mut cells = vec![];
            for cell in row {
                let mut l = self.wrap(cell, CELL, wide - 2.0 * PAD)?;
                if l.len() > CELL_LINES {
                    l.truncate(CELL_LINES);
                    l.push("…".into());
                }
                cells.push(l);
            }
            let tall =
                cells.iter().map(Vec::len).max().unwrap_or(1).max(1) as f32 * lead + 2.0 * PAD;
            self.room(tall)?;
            let top = self.y;
            for (i, cell) in cells.iter().enumerate() {
                let x = MARGIN + wide * i as f32;
                for (n, line) in cell.iter().enumerate() {
                    let y = top - PAD - lead * (n as f32 + 1.0) + CELL * 0.25;
                    self.show(x + PAD, y, CELL, line)?;
                }
            }
            let page = self.page()?;
            page.set_line_width(0.5);
            for i in 0..columns {
                page.rect(MARGIN + wide * i as f32, top - tall, wide, tall);
            }
            page.stroke();
            self.y = top - tall;
        }
        Ok(())
    }
}

/// The PDF's bytes, or why this content can't be one.
pub fn write(doc: &Doc) -> Result<Vec<u8>, String> {
    let mut w = Writer {
        font: Font::load()?,
        pages: vec![],
        y: 0.0,
        used: BTreeMap::new(),
    };
    let full = PAGE.0 - 2.0 * MARGIN;
    let title = clean(&doc.title).replace('\n', " ");
    if !title.trim().is_empty() {
        w.lines(MARGIN, full, 20.0, title.trim())?;
        w.y -= 10.0;
    }
    for block in &doc.blocks {
        match block {
            Block::Heading(level, text) => {
                let size = match level {
                    0 | 1 => 16.0,
                    2 => 13.5,
                    _ => 12.0,
                };
                // A heading isn't left alone at the foot of a page.
                w.room(size * 1.4 + BODY * 3.0)?;
                w.y -= size * 0.5;
                w.lines(MARGIN, full, size, text)?;
                w.y -= 2.0;
            }
            Block::Text(text) => {
                w.lines(MARGIN, full, BODY, text)?;
                w.y -= BODY * 0.6;
            }
            Block::List(items) => {
                for item in items {
                    w.room(BODY * 1.4)?;
                    w.show(MARGIN + 2.0, w.y - BODY * 1.4, BODY, "•")?;
                    w.lines(MARGIN + 14.0, full - 14.0, BODY, item)?;
                }
                w.y -= BODY * 0.6;
            }
            Block::Table(rows) => {
                w.y -= 4.0;
                w.table(rows)?;
                w.y -= BODY;
            }
        }
    }
    if w.pages.is_empty() {
        w.new_page()?;
    }
    Ok(assemble(w, &title))
}

fn packed(data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    // Writing to a Vec doesn't fail.
    let _ = enc.write_all(data);
    enc.finish().unwrap_or_default()
}

fn assemble(w: Writer, title: &str) -> Vec<u8> {
    let mut next = 1;
    let mut id = || {
        next += 1;
        Ref::new(next - 1)
    };
    let (catalog, tree, info) = (id(), id(), id());
    let (type0, cid, descriptor, file, cmap) = (id(), id(), id(), id(), id());
    let page_ids: Vec<(Ref, Ref)> = w.pages.iter().map(|_| (id(), id())).collect();
    let mut pdf = Pdf::new();
    pdf.catalog(catalog).pages(tree);
    pdf.pages(tree)
        .kids(page_ids.iter().map(|p| p.0))
        .count(page_ids.len() as i32);
    for ((page, content), body) in page_ids.iter().zip(w.pages) {
        let mut p = pdf.page(*page);
        p.media_box(Rect::new(0.0, 0.0, PAGE.0, PAGE.1));
        p.parent(tree);
        p.contents(*content);
        p.resources().fonts().pair(Name(b"F1"), type0);
        p.finish();
        pdf.stream(*content, &packed(&body.finish()))
            .filter(Filter::FlateDecode);
    }
    // The font: only the glyphs this document uses, under a subset tag.
    let used: BTreeSet<u16> = w.used.keys().copied().collect();
    let (data, name) = match font::subset(font::DATA, &used) {
        Some(d) => (d, format!("SESHAA+{}", font::NAME)),
        None => (font::DATA.to_vec(), font::NAME.to_string()),
    };
    let name = Name(name.as_bytes());
    let system = SystemInfo {
        registry: Str(b"Adobe"),
        ordering: Str(b"Identity"),
        supplement: 0,
    };
    pdf.type0_font(type0)
        .base_font(name)
        .encoding_predefined(Name(b"Identity-H"))
        .descendant_font(cid)
        .to_unicode(cmap);
    let mut c = pdf.cid_font(cid);
    c.subtype(CidFontType::Type2);
    c.base_font(name);
    c.system_info(system);
    c.font_descriptor(descriptor);
    c.default_width(0.0);
    c.cid_to_gid_map_predefined(Name(b"Identity"));
    let mut widths = c.widths();
    for g in &used {
        widths.consecutive(*g, [w.font.advance(*g)]);
    }
    widths.finish();
    c.finish();
    let (up, down, cap, bbox) = w.font.metrics();
    pdf.font_descriptor(descriptor)
        .name(name)
        .flags(FontFlags::NON_SYMBOLIC)
        .bbox(Rect::new(bbox[0], bbox[1], bbox[2], bbox[3]))
        .italic_angle(0.0)
        .ascent(up)
        .descent(down)
        .cap_height(cap)
        .stem_v(80.0)
        .font_file2(file);
    pdf.stream(file, &packed(&data))
        .filter(Filter::FlateDecode)
        .pair(Name(b"Length1"), data.len() as i32);
    // What each glyph stands for, so the text can be selected and read.
    let mut map = UnicodeCmap::new(Name(b"Custom"), system);
    for (g, c) in &w.used {
        map.pair(*g, *c);
    }
    pdf.cmap(cmap, &map.finish());
    let mut i = pdf.document_info(info);
    if !title.trim().is_empty() {
        i.title(TextStr(title.trim()));
    }
    i.producer(TextStr("sesh"));
    i.finish();
    pdf.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> Doc {
        Doc {
            title: "Energy 2026".into(),
            blocks: vec![
                Block::Heading(1, "Summary".into()),
                Block::Text("Prices rose in the spring. Ünïcödé, Ελληνικά and Кириллица are set as written.\nA second paragraph.".into()),
                Block::List(vec!["Nordline: 240 kr".into(), "Skarv: 310 kr".into()]),
                Block::Heading(2, "By month".into()),
                Block::Table(vec![
                    vec!["Month".into(), "kWh".into()],
                    vec!["January".into(), "412".into()],
                    vec!["February".into()],
                ]),
            ],
        }
    }

    fn has(bytes: &[u8], what: &str) -> bool {
        bytes.windows(what.len()).any(|w| w == what.as_bytes())
    }

    #[test]
    fn a_pdf_is_made_from_plain_structure_and_holds_nothing_active() {
        // specs/028 FR-007, US2 scenario 6.
        let mut d = doc();
        // Content that names what a PDF could do is only text on a page.
        d.blocks.push(Block::Text(
            "/JavaScript (app.alert(1)) /OpenAction /URI (https://evil.example) /Launch <script>"
                .into(),
        ));
        let bytes = write(&d).unwrap();
        assert!(bytes.starts_with(b"%PDF-1.") && has(&bytes, "%%EOF"));
        assert!(has(&bytes, "/Type /Page") && has(&bytes, "/FontFile2"));
        assert!(has(&bytes, "+DejaVuSans") && has(&bytes, "/Identity-H"));
        // Every stream is packed, and nothing outside them names an
        // action, a script, a link, a form, an attachment or an image.
        for bad in [
            "/JavaScript",
            "/JS",
            "/OpenAction",
            "/AA",
            "/URI",
            "/Launch",
            "/Annots",
            "/AcroForm",
            "/EmbeddedFile",
            "/XObject",
            "/GoToR",
            "/SubmitForm",
            "/RichMedia",
            "evil.example",
        ] {
            assert!(!has(&bytes, bad), "the PDF holds {bad}");
        }
        // Small: the font is cut down to what the text uses.
        assert!(bytes.len() < 60_000, "{} bytes", bytes.len());
    }

    #[test]
    fn long_content_runs_onto_more_pages_within_a_limit() {
        let para = "word ".repeat(400);
        let pages = |n: usize| {
            let d = Doc {
                title: String::new(),
                blocks: (0..n).map(|_| Block::Text(para.clone())).collect(),
            };
            write(&d).map(|b| b.windows(11).filter(|w| w == b"/Type /Page").count() - 1)
        };
        // "/Type /Page" also starts "/Type /Pages", once.
        assert_eq!(pages(0).unwrap(), 1, "an empty document is one page");
        let some = pages(10).unwrap();
        assert!(some > 2 && some < 20, "{some}");
        assert!(pages(400).unwrap_err().contains("200 pages"));
        // A table with many rows breaks across pages too.
        let rows: Vec<Vec<String>> = (0..200)
            .map(|i| vec![format!("row {i}"), "x".into()])
            .collect();
        let d = Doc {
            title: String::new(),
            blocks: vec![Block::Table(rows)],
        };
        let n = write(&d)
            .unwrap()
            .windows(11)
            .filter(|w| w == b"/Type /Page")
            .count()
            - 1;
        assert!(n >= 3, "{n}");
    }

    #[test]
    fn what_cant_be_set_is_refused_in_plain_words() {
        for text in ["会议记录", "مرحبا", "שלום", "नमस्ते", "smile 🙂"] {
            let d = Doc {
                title: String::new(),
                blocks: vec![Block::Text(text.into())],
            };
            assert_eq!(write(&d).unwrap_err(), NOT_SET, "{text}");
        }
        let wide = Doc {
            title: String::new(),
            blocks: vec![Block::Table(vec![vec!["x".to_string(); 9]])],
        };
        assert!(write(&wide).unwrap_err().contains("at most 8 columns"));
        // Control and direction characters are dropped, not refused.
        let d = Doc {
            title: "a\u{202e}b\u{0}".into(),
            blocks: vec![Block::Text("tab\there\u{200b}".into())],
        };
        assert!(write(&d).is_ok());
    }

    #[test]
    fn text_is_wrapped_to_the_line_and_a_long_word_is_cut() {
        let w = Writer {
            font: Font::load().unwrap(),
            pages: vec![],
            y: 0.0,
            used: BTreeMap::new(),
        };
        let lines = w
            .wrap("one two three four five six seven", 11.0, 60.0)
            .unwrap();
        assert!(lines.len() > 2);
        assert_eq!(lines.join(" "), "one two three four five six seven");
        for l in &lines {
            assert!(w.width(l, 11.0).unwrap() <= 60.0, "{l}");
        }
        let cut = w.wrap(&"x".repeat(100), 11.0, 60.0).unwrap();
        assert!(cut.len() > 5 && cut.concat() == "x".repeat(100));
        assert_eq!(w.wrap("a\n\nb", 11.0, 60.0).unwrap(), ["a", "", "b"]);
    }

    /// Writes the sample documents where `SESH_MAKE_SAMPLES` says, to
    /// open them in real programs by hand.
    #[test]
    fn samples() {
        let Ok(dir) = std::env::var("SESH_MAKE_SAMPLES") else {
            return;
        };
        std::fs::write(format!("{dir}/sample.pdf"), write(&doc()).unwrap()).unwrap();
        use super::super::xlsx::{Cell, Sheet};
        let t = |s: &str| Cell::Text(s.into());
        let sheets = [Sheet {
            title: "Energy 2026".into(),
            rows: vec![
                vec![t("Month"), t("kWh"), t("Paid")],
                vec![t("January"), Cell::Number(412.5), Cell::Bool(true)],
                vec![t("=SUM(B2:B9)"), Cell::Empty, t("Ελληνικά 会议")],
            ],
        }];
        std::fs::write(
            format!("{dir}/sample.xlsx"),
            super::super::xlsx::write(&sheets),
        )
        .unwrap();
    }
}
