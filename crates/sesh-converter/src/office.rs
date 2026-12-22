//! An office document's text, taken from its own parts: Word, Excel and
//! PowerPoint (OOXML, macro-enabled ones too) and OpenDocument. The ZIP
//! is opened with limits on its entries and their sizes; nothing in it
//! runs, and a macro project is never read (specs/106 FR-004).

use crate::Refused;
use std::io::{Cursor, Read};

/// The most entries a document's ZIP may hold.
const MAX_ENTRIES: usize = 5000;
/// The most bytes read out of one part.
const MAX_PART: u64 = 32 << 20;
/// The most bytes read out of all parts.
const MAX_ALL: u64 = 96 << 20;

struct Parts {
    zip: zip::ZipArchive<Cursor<Vec<u8>>>,
    read: u64,
}

impl Parts {
    fn names(&self) -> Vec<String> {
        self.zip
            .file_names()
            .filter_map(Result::ok)
            .map(|n| n.into_owned())
            .collect()
    }

    /// One part's text, if the document has it.
    fn part(&mut self, name: &str) -> Result<Option<String>, Refused> {
        let mut f = match self.zip.by_name(name) {
            Ok(f) => f,
            Err(zip::result::ZipError::FileNotFound) => return Ok(None),
            Err(_) => return Err(Refused::Unreadable),
        };
        let left = MAX_ALL.saturating_sub(self.read).min(MAX_PART);
        let mut out = Vec::new();
        (&mut f)
            .take(left + 1)
            .read_to_end(&mut out)
            .map_err(|_| Refused::Unreadable)?;
        if out.len() as u64 > left {
            return Err(Refused::TooLarge);
        }
        self.read += out.len() as u64;
        Ok(Some(String::from_utf8_lossy(&out).into_owned()))
    }
}

/// The text of an office document.
pub fn text(bytes: Vec<u8>) -> Result<String, Refused> {
    let zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| Refused::Unreadable)?;
    if zip.len() > MAX_ENTRIES {
        return Err(Refused::TooLarge);
    }
    let mut p = Parts { zip, read: 0 };
    let names = p.names();
    let has = |n: &str| names.iter().any(|x| x == n);
    let text = if has("word/document.xml") {
        word(&mut p)?
    } else if has("xl/workbook.xml") {
        sheet(&mut p, &names)?
    } else if has("ppt/presentation.xml") {
        slides(&mut p, &names)?
    } else if has("content.xml") {
        let xml = p.part("content.xml")?.unwrap_or_default();
        walk(&xml, &ODF)
    } else {
        return Err(Refused::Archive);
    };
    Ok(tidy(&text))
}

/// How one kind of part's XML turns into text.
struct Rules {
    /// Elements whose character data is kept; none means all.
    inside: &'static [&'static str],
    /// Elements that end a line when they close.
    lines: &'static [&'static str],
    /// Empty elements that are a tab, a line break or a space.
    tabs: &'static [&'static str],
    breaks: &'static [&'static str],
    spaces: &'static [&'static str],
    /// Elements whose content is dropped.
    skip: &'static [&'static str],
}

const WORD: Rules = Rules {
    inside: &["w:t"],
    lines: &["w:p"],
    tabs: &["w:tab"],
    breaks: &["w:br", "w:cr"],
    spaces: &[],
    skip: &["w:instrText", "w:delText"],
};

const SLIDE: Rules = Rules {
    inside: &["a:t"],
    lines: &["a:p"],
    tabs: &[],
    breaks: &["a:br"],
    spaces: &[],
    skip: &[],
};

const ODF: Rules = Rules {
    inside: &["text:p", "text:h"],
    lines: &["text:p", "text:h", "table:table-row"],
    tabs: &["text:tab", "table:table-cell"],
    breaks: &["text:line-break"],
    spaces: &["text:s"],
    skip: &["office:annotation", "text:note-citation", "office:scripts"],
};

fn word(p: &mut Parts) -> Result<String, Refused> {
    let xml = p.part("word/document.xml")?.unwrap_or_default();
    Ok(walk(&xml, &WORD))
}

/// The parts named `prefix` + a number + ".xml", in their number's order.
fn numbered(names: &[String], prefix: &str) -> Vec<String> {
    let mut v: Vec<(u64, String)> = names
        .iter()
        .filter_map(|n| {
            let num = n.strip_prefix(prefix)?.strip_suffix(".xml")?;
            num.parse().ok().map(|k| (k, n.clone()))
        })
        .collect();
    v.sort();
    v.into_iter().map(|(_, n)| n).collect()
}

fn slides(p: &mut Parts, names: &[String]) -> Result<String, Refused> {
    let mut out = String::new();
    for n in numbered(names, "ppt/slides/slide") {
        out.push_str(&walk(&p.part(&n)?.unwrap_or_default(), &SLIDE));
        out.push('\n');
    }
    Ok(out)
}

fn sheet(p: &mut Parts, names: &[String]) -> Result<String, Refused> {
    let shared = strings(&p.part("xl/sharedStrings.xml")?.unwrap_or_default());
    let mut out = String::new();
    for n in numbered(names, "xl/worksheets/sheet") {
        cells(&p.part(&n)?.unwrap_or_default(), &shared, &mut out);
        out.push('\n');
    }
    Ok(out)
}

/// A workbook's shared strings, in order: each `si`'s runs of text,
/// without its phonetic guide.
fn strings(xml: &str) -> Vec<String> {
    let mut all = vec![];
    let mut cur = String::new();
    let (mut in_t, mut in_ph) = (false, false);
    for t in Tokens::new(xml) {
        match t {
            Token::Open { name: "si", .. } => cur.clear(),
            Token::Open {
                name: "rPh",
                empty: false,
                ..
            } => in_ph = true,
            Token::Open {
                name: "t",
                empty: false,
                ..
            } => in_t = true,
            Token::Close("rPh") => in_ph = false,
            Token::Close("t") => in_t = false,
            Token::Close("si") => all.push(std::mem::take(&mut cur)),
            Token::Text(s) if in_t && !in_ph => cur.push_str(&unescape(s)),
            _ => {}
        }
    }
    all
}

/// A worksheet's cells, a row a line, cells apart by tabs.
fn cells(xml: &str, shared: &[String], out: &mut String) {
    let mut row: Vec<String> = vec![];
    let mut kind = String::new();
    let mut value = String::new();
    let mut in_value = false;
    for t in Tokens::new(xml) {
        match t {
            Token::Open { name, attrs, empty } => match name {
                "row" => row.clear(),
                "c" if empty => row.push(String::new()),
                "c" => {
                    kind = attr(attrs, "t").unwrap_or_default();
                    value.clear();
                }
                "v" | "t" if !empty => in_value = true,
                _ => {}
            },
            Token::Close(name) => match name {
                "v" | "t" => in_value = false,
                "c" => row.push(match kind.as_str() {
                    "s" => value
                        .trim()
                        .parse::<usize>()
                        .ok()
                        .and_then(|i| shared.get(i).cloned())
                        .unwrap_or_default(),
                    _ => value.clone(),
                }),
                "row" => {
                    out.push_str(&row.join("\t"));
                    out.push('\n');
                }
                _ => {}
            },
            Token::Text(s) if in_value => value.push_str(&unescape(s)),
            Token::Text(_) => {}
        }
    }
}

/// The text of one part, by its rules.
fn walk(xml: &str, r: &Rules) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    let mut skipping = 0usize;
    for t in Tokens::new(xml) {
        match t {
            Token::Open { name, attrs, empty } => {
                if r.skip.contains(&name) {
                    if !empty {
                        skipping += 1;
                    }
                    continue;
                }
                if skipping > 0 {
                    continue;
                }
                if r.tabs.contains(&name) {
                    out.push('\t');
                } else if r.breaks.contains(&name) {
                    out.push('\n');
                } else if r.spaces.contains(&name) {
                    let n = attr(attrs, "text:c")
                        .and_then(|c| c.parse::<usize>().ok())
                        .unwrap_or(1)
                        .min(64);
                    out.push_str(&" ".repeat(n));
                }
                if !empty && r.inside.contains(&name) {
                    depth += 1;
                }
                if empty && r.lines.contains(&name) {
                    out.push('\n');
                }
            }
            Token::Close(name) => {
                if r.skip.contains(&name) {
                    skipping = skipping.saturating_sub(1);
                    continue;
                }
                if skipping > 0 {
                    continue;
                }
                if r.inside.contains(&name) {
                    depth = depth.saturating_sub(1);
                }
                if r.lines.contains(&name) {
                    out.push('\n');
                }
            }
            Token::Text(s) if skipping == 0 && (r.inside.is_empty() || depth > 0) => {
                out.push_str(&unescape(s));
            }
            Token::Text(_) => {}
        }
    }
    out
}

/// Lines trimmed of trailing spaces and tabs, no more than one empty line
/// in a row.
fn tidy(s: &str) -> String {
    let mut out = String::new();
    let mut empty = 0;
    for line in s.lines() {
        let line = line.trim_end_matches([' ', '\t']);
        if line.trim().is_empty() {
            empty += 1;
            if empty > 1 {
                continue;
            }
        } else {
            empty = 0;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

enum Token<'a> {
    Open {
        name: &'a str,
        attrs: &'a str,
        empty: bool,
    },
    Close(&'a str),
    Text(&'a str),
}

/// A plain walk over XML's tags and text: enough for an office part,
/// which is all this reads. Comments, processing instructions, CDATA
/// markers and declarations are passed over.
struct Tokens<'a> {
    s: &'a str,
    at: usize,
}

impl<'a> Tokens<'a> {
    fn new(s: &'a str) -> Self {
        Tokens { s, at: 0 }
    }
}

impl<'a> Iterator for Tokens<'a> {
    type Item = Token<'a>;
    fn next(&mut self) -> Option<Token<'a>> {
        loop {
            let rest = &self.s[self.at..];
            if rest.is_empty() {
                return None;
            }
            if !rest.starts_with('<') {
                let end = rest.find('<').unwrap_or(rest.len());
                self.at += end;
                return Some(Token::Text(&rest[..end]));
            }
            let (end_marker, skip) = if rest.starts_with("<!--") {
                ("-->", true)
            } else if let Some(body) = rest.strip_prefix("<![CDATA[") {
                // Its content is text.
                let end = body.find("]]>").unwrap_or(body.len());
                self.at += 9 + end + 3.min(body.len() - end);
                return Some(Token::Text(&body[..end]));
            } else if rest.starts_with("<?") {
                ("?>", true)
            } else if rest.starts_with("<!") {
                (">", true)
            } else {
                (">", false)
            };
            let Some(end) = rest.find(end_marker) else {
                self.at = self.s.len();
                return None;
            };
            let tag = &rest[1..end];
            self.at += end + end_marker.len();
            if skip {
                continue;
            }
            if let Some(name) = tag.strip_prefix('/') {
                return Some(Token::Close(name.trim()));
            }
            let empty = tag.ends_with('/');
            let tag = tag.trim_end_matches('/');
            let (name, attrs) = match tag.find(|c: char| c.is_whitespace()) {
                Some(i) => (&tag[..i], &tag[i..]),
                None => (tag, ""),
            };
            return Some(Token::Open { name, attrs, empty });
        }
    }
}

/// One attribute's value, unescaped.
fn attr(attrs: &str, key: &str) -> Option<String> {
    let mut rest = attrs;
    while let Some(i) = rest.find(key) {
        let after = &rest[i + key.len()..];
        let before_ok = i == 0 || rest[..i].ends_with(char::is_whitespace);
        if before_ok && let Some(v) = after.trim_start().strip_prefix('=') {
            let v = v.trim_start();
            let q = v.chars().next()?;
            if q == '"' || q == '\'' {
                let body = &v[1..];
                let end = body.find(q)?;
                return Some(unescape(&body[..end]));
            }
        }
        rest = after;
    }
    None
}

/// XML's character references and the five named entities.
pub fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let Some(end) = after.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = after;
            continue;
        };
        let name = &after[..end];
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16)
                .ok()
                .and_then(char::from_u32),
            n if n.starts_with('#') => n[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match c {
            Some(c) if c != '\0' => out.push(c),
            _ => {
                out.push('&');
                out.push_str(name);
                out.push(';');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}
