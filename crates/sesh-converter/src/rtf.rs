//! An RTF document's text: its words, without its control words, font
//! and colour tables, pictures or embedded objects.

/// Destinations whose content is not the document's text.
const SKIP: [&str; 18] = [
    "fonttbl",
    "colortbl",
    "stylesheet",
    "info",
    "pict",
    "object",
    "objdata",
    "themedata",
    "latentstyles",
    "listtable",
    "listoverridetable",
    "rsidtbl",
    "generator",
    "xmlnstbl",
    "datastore",
    "header",
    "footer",
    "fldinst",
];

/// Windows-1252's characters for 0x80 to 0x9F; the rest are Latin-1.
const CP1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

fn cp1252(b: u8) -> char {
    match b {
        0x80..=0x9f => CP1252[(b - 0x80) as usize],
        _ => b as char,
    }
}

struct Group {
    skip: bool,
    /// Characters to skip after a `\u` (its `\uc`).
    uc: usize,
}

/// The text of an RTF document.
pub fn text(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut stack = vec![Group { skip: false, uc: 1 }];
    let mut i = 0;
    let mut pending_skip = 0usize;
    // Whether the next control word opens a group's destination.
    let mut group_start = false;
    while i < bytes.len() {
        let b = bytes[i];
        let skip = stack.last().is_some_and(|g| g.skip);
        match b {
            b'{' => {
                let (skip, uc) = stack.last().map(|g| (g.skip, g.uc)).unwrap_or((false, 1));
                stack.push(Group { skip, uc });
                group_start = true;
                i += 1;
                continue;
            }
            b'}' => {
                if stack.len() > 1 {
                    stack.pop();
                }
                i += 1;
            }
            b'\\' => {
                i += 1;
                let Some(&c) = bytes.get(i) else { break };
                if c.is_ascii_alphabetic() {
                    let start = i;
                    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let word = std::str::from_utf8(&bytes[start..i]).unwrap_or("");
                    let nstart = i;
                    if i < bytes.len() && (bytes[i] == b'-' || bytes[i].is_ascii_digit()) {
                        i += 1;
                        while i < bytes.len() && bytes[i].is_ascii_digit() {
                            i += 1;
                        }
                    }
                    let num: Option<i64> = std::str::from_utf8(&bytes[nstart..i])
                        .ok()
                        .and_then(|n| n.parse().ok());
                    if i < bytes.len() && bytes[i] == b' ' {
                        i += 1;
                    }
                    if group_start
                        && SKIP.contains(&word)
                        && let Some(g) = stack.last_mut()
                    {
                        g.skip = true;
                    }
                    group_start = false;
                    if skip || stack.last().is_some_and(|g| g.skip) {
                        continue;
                    }
                    match word {
                        "par" | "line" | "sect" | "page" | "row" => out.push('\n'),
                        "tab" | "cell" => out.push('\t'),
                        "emdash" => out.push('—'),
                        "endash" => out.push('–'),
                        "lquote" => out.push('‘'),
                        "rquote" => out.push('’'),
                        "ldblquote" => out.push('“'),
                        "rdblquote" => out.push('”'),
                        "bullet" => out.push('•'),
                        "uc" => {
                            if let (Some(g), Some(n)) = (stack.last_mut(), num) {
                                g.uc = n.clamp(0, 8) as usize;
                            }
                        }
                        "u" => {
                            if let Some(n) = num {
                                let n = if n < 0 { n + 65536 } else { n };
                                if let Some(ch) = u32::try_from(n).ok().and_then(char::from_u32) {
                                    out.push(ch);
                                }
                                pending_skip = stack.last().map_or(1, |g| g.uc);
                            }
                        }
                        _ => {}
                    }
                    continue;
                }
                group_start = false;
                match c {
                    b'*' => {
                        if let Some(g) = stack.last_mut() {
                            g.skip = true;
                        }
                        i += 1;
                    }
                    b'\'' => {
                        let hex = bytes.get(i + 1..i + 3).unwrap_or(b"");
                        i += 3;
                        if let Some(v) = std::str::from_utf8(hex)
                            .ok()
                            .and_then(|h| u8::from_str_radix(h, 16).ok())
                        {
                            if pending_skip > 0 {
                                pending_skip -= 1;
                            } else if !skip {
                                out.push(cp1252(v));
                            }
                        }
                    }
                    b'~' => {
                        if !skip {
                            out.push(' ');
                        }
                        i += 1;
                    }
                    b'\\' | b'{' | b'}' => {
                        if !skip {
                            out.push(c as char);
                        }
                        i += 1;
                    }
                    b'\n' | b'\r' => {
                        if !skip {
                            out.push('\n');
                        }
                        i += 1;
                    }
                    _ => i += 1,
                }
                continue;
            }
            b'\r' | b'\n' => i += 1,
            _ => {
                if pending_skip > 0 {
                    pending_skip -= 1;
                } else if !skip {
                    out.push(b as char);
                }
                i += 1;
            }
        }
        group_start = false;
    }
    out.lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}
