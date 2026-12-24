//! The one header parser (specs/119 research R4, data-model.md "A
//! header"): a file may start with lines of `key: value` between two
//! `---` lines. A key is lower-case words; a value is plain text on one
//! line. This module reads the pairs as they are written and writes
//! them back the same way; which keys a file takes, and what a repeated
//! or unknown one means, is its feature's to say. No YAML: nothing here
//! reads a list, a quote or a nested value.

/// The line that opens and closes a header.
const FENCE: &str = "---";

/// A file's header and the rest of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed<'a> {
    /// Each `key: value`, in the file's order, as written (repeated and
    /// unknown keys included).
    pub pairs: Vec<(String, String)>,
    /// Everything after the header; the whole text when there is none.
    pub body: &'a str,
}

impl Parsed<'_> {
    /// The first value of `key`.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Every value of `key`, in order.
    pub fn all(&self, key: &str) -> Vec<&str> {
        self.pairs
            .iter()
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .collect()
    }
}

/// Why a header does not read: the line (counted from 1) it stops at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderError {
    /// It opens and never closes; the line it opened on.
    Unclosed(usize),
    /// A line between the fences that is not `key: value`.
    Line(usize),
}

impl HeaderError {
    /// The line it stops at.
    pub fn line(self) -> usize {
        match self {
            HeaderError::Unclosed(n) | HeaderError::Line(n) => n,
        }
    }
}

/// Whether `k` is a key: a lower-case letter, then lower-case letters,
/// digits and `_`, at most 40.
pub fn key_ok(k: &str) -> bool {
    let b = k.as_bytes();
    !b.is_empty()
        && b.len() <= 40
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
}

/// A value made one line: line ends and other control characters become
/// spaces, and it is trimmed.
pub fn one_line(v: &str) -> String {
    v.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

/// Reads `text`'s header, if its first line opens one.
pub fn read(text: &str) -> Result<Parsed<'_>, HeaderError> {
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return Ok(Parsed {
            pairs: vec![],
            body: text,
        });
    };
    if first.trim_end_matches(['\n', '\r']) != FENCE {
        return Ok(Parsed {
            pairs: vec![],
            body: text,
        });
    }
    let mut pairs = vec![];
    let mut at = first.len();
    for (n, line) in lines.enumerate() {
        at += line.len();
        let l = line.trim_end_matches(['\n', '\r']);
        if l == FENCE {
            return Ok(Parsed {
                pairs,
                body: &text[at..],
            });
        }
        let Some((k, v)) = l.split_once(':') else {
            return Err(HeaderError::Line(n + 2));
        };
        if !key_ok(k) {
            return Err(HeaderError::Line(n + 2));
        }
        pairs.push((k.to_string(), v.trim().to_string()));
    }
    Err(HeaderError::Unclosed(1))
}

/// Writes a header of `pairs` and then `body`. With no pairs there is no
/// header: the body alone.
pub fn write(pairs: &[(&str, &str)], body: &str) -> String {
    if pairs.is_empty() {
        return body.to_string();
    }
    let mut out = String::from(FENCE);
    out.push('\n');
    for (k, v) in pairs {
        debug_assert!(key_ok(k), "a header's key is a lower-case word");
        out.push_str(k);
        out.push_str(": ");
        out.push_str(&one_line(v));
        out.push('\n');
    }
    out.push_str(FENCE);
    out.push('\n');
    out.push_str(body);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_is_read_and_written_back_unchanged() {
        // specs/119 T007
        let text = "---\nname: Sam Okafor\nsummary: Plays the cello; lives in Leeds: north side\nalso: Sammy\n---\n- Likes tea (2026-12-24, chat)\n";
        let p = read(text).unwrap();
        assert_eq!(
            p.pairs,
            vec![
                ("name".to_string(), "Sam Okafor".to_string()),
                (
                    "summary".to_string(),
                    "Plays the cello; lives in Leeds: north side".to_string()
                ),
                ("also".to_string(), "Sammy".to_string()),
            ]
        );
        assert_eq!(p.body, "- Likes tea (2026-12-24, chat)\n");
        assert_eq!(p.get("name"), Some("Sam Okafor"));
        assert_eq!(p.get("missing"), None);
        let pairs: Vec<(&str, &str)> = p
            .pairs
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert_eq!(write(&pairs, p.body), text);
    }

    #[test]
    fn a_file_with_no_header_is_all_body() {
        for text in [
            "",
            "- an entry\n",
            "# Heading\n---\nnot: a header\n---\n",
            "--- \nx: y\n",
            "----\nx: y\n---\n",
        ] {
            let p = read(text).unwrap();
            assert!(p.pairs.is_empty(), "{text:?}");
            assert_eq!(p.body, text);
            assert_eq!(write(&[], p.body), text);
        }
        // An empty header is a header with no pairs.
        let p = read("---\n---\nbody\n").unwrap();
        assert!(p.pairs.is_empty());
        assert_eq!(p.body, "body\n");
    }

    #[test]
    fn a_header_that_does_not_read_is_refused_with_its_line() {
        assert_eq!(read("---\nname: x\n"), Err(HeaderError::Unclosed(1)));
        assert_eq!(read("---\n"), Err(HeaderError::Unclosed(1)));
        assert_eq!(
            read("---\nname: x\nno colon here\n---\n"),
            Err(HeaderError::Line(3))
        );
        assert_eq!(read("---\nName: x\n---\n"), Err(HeaderError::Line(2)));
        assert_eq!(read("---\n: x\n---\n"), Err(HeaderError::Line(2)));
        assert_eq!(read("---\n- a list\n---\n"), Err(HeaderError::Line(2)));
        assert_eq!(read("---\n\n---\n"), Err(HeaderError::Line(2)));
        assert_eq!(HeaderError::Line(3).line(), 3);
    }

    #[test]
    fn unknown_and_repeated_keys_are_handed_over_as_written() {
        let text = "---\nwhen: 05:30\nwhen: 09:45\ncolour: blue\nwhen: 12,15:00\n---\n";
        let p = read(text).unwrap();
        assert_eq!(p.all("when"), vec!["05:30", "09:45", "12,15:00"]);
        assert_eq!(p.get("colour"), Some("blue"));
        assert_eq!(p.pairs.len(), 4);
        assert_eq!(p.body, "");
    }

    #[test]
    fn a_value_is_written_on_one_line() {
        let out = write(&[("summary", "one\ntwo\r\n---\nx: y")], "body\n");
        assert_eq!(out, "---\nsummary: one two  --- x: y\n---\nbody\n");
        let p = read(&out).unwrap();
        assert_eq!(p.pairs.len(), 1);
        assert_eq!(p.body, "body\n");
        // Windows line ends read the same.
        let p = read("---\r\nname: x\r\n---\r\nbody\r\n").unwrap();
        assert_eq!(p.get("name"), Some("x"));
        assert_eq!(p.body, "body\r\n");
    }
}
