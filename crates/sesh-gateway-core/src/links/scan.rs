//! Finding the addresses in a reply (specs/090 FR-002): wherever a
//! renderer could follow one, after decoding the text as it would.
//!
//! The text is first decoded: HTML character references (`&#58;`,
//! `&colon;`) become their characters, each remembering where it starts
//! in the text as written, so that a span found in the decoded text is
//! replaced in the written one. Then two passes: the structures that
//! hold an address (a Markdown destination or definition, an autolink,
//! an HTML attribute's value, a CSS `url(…)`), then bare addresses in
//! what is left. Found more than a renderer would follow is safe: it is
//! only checked.

/// The text as a renderer reads it.
pub(super) struct Decoded {
    pub chars: Vec<char>,
    /// Where each character starts in the written text, and its length
    /// after the last.
    pub at: Vec<usize>,
}

/// The kinds of place an address is found in. A bare one is shown as a
/// link named by its site when it is stopped; any other is replaced in
/// place by the ask page's address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// A Markdown destination or link definition.
    Dest,
    /// An autolink, `<scheme:…>`.
    Angle,
    /// An HTML attribute's value, or a CSS `url(…)`.
    Attr,
    /// A bare `http:`/`https:` or `www.` address.
    Bare,
}

/// One address found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Found {
    pub kind: Kind,
    /// The span replaced, in decoded characters.
    pub start: usize,
    pub end: usize,
    /// The address as a browser would take it.
    pub value: String,
    /// The text ended before the address did: more may follow.
    pub open: bool,
}

/// The character references a browser decodes to something an address
/// can hold. Any other named reference is left as written.
const NAMED: &[(&str, char)] = &[
    ("amp", '&'),
    ("AMP", '&'),
    ("lt", '<'),
    ("LT", '<'),
    ("gt", '>'),
    ("GT", '>'),
    ("quot", '"'),
    ("QUOT", '"'),
    ("apos", '\''),
    ("colon", ':'),
    ("sol", '/'),
    ("bsol", '\\'),
    ("period", '.'),
    ("comma", ','),
    ("semi", ';'),
    ("excl", '!'),
    ("quest", '?'),
    ("num", '#'),
    ("percnt", '%'),
    ("equals", '='),
    ("plus", '+'),
    ("lpar", '('),
    ("rpar", ')'),
    ("lsqb", '['),
    ("lbrack", '['),
    ("rsqb", ']'),
    ("rbrack", ']'),
    ("lcub", '{'),
    ("lbrace", '{'),
    ("rcub", '}'),
    ("rbrace", '}'),
    ("lowbar", '_'),
    ("commat", '@'),
    ("dollar", '$'),
    ("ast", '*'),
    ("midast", '*'),
    ("hyphen", '-'),
    ("tilde", '~'),
    ("grave", '`'),
    ("Hat", '^'),
    ("verbar", '|'),
    ("vert", '|'),
    ("Tab", '\t'),
    ("NewLine", '\n'),
    ("nbsp", '\u{a0}'),
];

/// The references a browser decodes without their `;`.
const LEGACY: &[&str] = &["amp", "AMP", "lt", "LT", "gt", "GT", "quot", "QUOT"];

pub(super) fn decode(text: &str) -> Decoded {
    let mut chars = Vec::with_capacity(text.len());
    let mut at = Vec::with_capacity(text.len() + 1);
    let b = text.as_bytes();
    let mut i = 0;
    while i < text.len() {
        if b[i] == b'&'
            && let Some((c, n)) = reference(&text[i..])
        {
            chars.push(c);
            at.push(i);
            i += n;
            continue;
        }
        let c = text[i..].chars().next().unwrap_or('\0');
        chars.push(c);
        at.push(i);
        i += c.len_utf8();
    }
    at.push(text.len());
    Decoded { chars, at }
}

/// A character reference at the start of `s` (which starts with `&`):
/// its character and its length as written.
fn reference(s: &str) -> Option<(char, usize)> {
    let b = s.as_bytes();
    if b.get(1) == Some(&b'#') {
        let hex = matches!(b.get(2), Some(b'x' | b'X'));
        let from = if hex { 3 } else { 2 };
        let digits = s[from..]
            .bytes()
            .take_while(|c| {
                if hex {
                    c.is_ascii_hexdigit()
                } else {
                    c.is_ascii_digit()
                }
            })
            .count();
        if digits == 0 {
            return None;
        }
        let n: u32 = u32::from_str_radix(&s[from..from + digits], if hex { 16 } else { 10 })
            .unwrap_or(0xFFFD);
        let c = match n {
            0 => '\u{FFFD}',
            n => char::from_u32(n).unwrap_or('\u{FFFD}'),
        };
        let mut len = from + digits;
        if b.get(len) == Some(&b';') {
            len += 1;
        }
        return Some((c, len));
    }
    let name_len = s[1..]
        .bytes()
        .take_while(|c| c.is_ascii_alphanumeric())
        .count();
    let name = &s[1..1 + name_len];
    if b.get(1 + name_len) == Some(&b';')
        && let Some((_, c)) = NAMED.iter().find(|(n, _)| *n == name)
    {
        return Some((*c, name_len + 2));
    }
    // A legacy name decodes without its `;`, even followed by letters.
    LEGACY
        .iter()
        .filter(|n| name.starts_with(**n))
        .max_by_key(|n| n.len())
        .and_then(|n| NAMED.iter().find(|(m, _)| m == n))
        .map(|(n, c)| (*c, n.len() + 1))
}

fn ws(c: char) -> bool {
    c.is_whitespace()
}

/// `v` as a browser's URL parser first takes it: leading and trailing
/// C0 controls and spaces stripped, tabs and newlines dropped.
fn browser_trim(v: &str) -> String {
    v.trim_matches(|c: char| c.is_whitespace() || c <= '\u{1f}')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect()
}

/// Whether `v` (trimmed as a browser does) names a scheme or starts as
/// a scheme-relative address: something a browser goes off to.
pub(super) fn url_like(v: &str) -> bool {
    let v = browser_trim(v);
    if v.starts_with("//") || v.starts_with("\\\\") || v.starts_with("/\\") || v.starts_with("\\/")
    {
        return true;
    }
    let mut cs = v.chars();
    match cs.next() {
        Some(c) if c.is_ascii_alphabetic() => {}
        _ => return false,
    }
    for c in cs {
        if c == ':' {
            return true;
        }
        if !(c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-')) {
            return false;
        }
    }
    false
}

/// Whether `v` could still become [`url_like`] as more text follows.
fn could_be(v: &str) -> bool {
    let v = v.trim_start_matches(|c: char| c.is_whitespace() || c <= '\u{1f}');
    if url_like(v) {
        return true;
    }
    match v.chars().next() {
        None => true,
        Some('/' | '\\') => v.chars().count() == 1,
        Some(c) if c.is_ascii_alphabetic() => v
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-')),
        _ => false,
    }
}

fn starts_ci(d: &[char], i: usize, word: &str) -> bool {
    let w: Vec<char> = word.chars().collect();
    d.len() >= i + w.len()
        && d[i..i + w.len()]
            .iter()
            .zip(&w)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// Every address in `d`, in order, none overlapping.
pub(super) fn find(d: &Decoded) -> Vec<Found> {
    let d = &d.chars;
    let mut found = structures(d);
    let mut bare = Vec::new();
    let mut from = 0;
    for f in &found {
        bare.extend(bares(d, from, f.start));
        from = f.end.max(from);
    }
    bare.extend(bares(d, from, d.len()));
    found.extend(bare);
    found.sort_by_key(|f| f.start);
    found
}

/// The structures that hold an address, left to right; one found inside
/// another's span isn't looked for.
fn structures(d: &[char]) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    let mut i = 0;
    while i < d.len() {
        let got = match d[i] {
            ']' if d.get(i + 1) == Some(&'(') => dest(d, i + 2, true),
            ']' if d.get(i + 1) == Some(&':') => dest(d, i + 2, false),
            '<' => angle(d, i + 1),
            '=' if attribute_before(d, i) => attr(d, i + 1),
            'u' | 'U'
                if starts_ci(d, i, "url(") && !(i > 0 && d[i - 1].is_ascii_alphanumeric()) =>
            {
                css(d, i + 4)
            }
            _ => None,
        };
        match got {
            Some(f) => {
                i = f.end.max(i + 1);
                out.push(f);
            }
            None => i += 1,
        }
    }
    out
}

/// A Markdown destination after `](` (`inline`), or a definition's after
/// `]:`.
fn dest(d: &[char], mut j: usize, inline: bool) -> Option<Found> {
    let opener = j;
    let mut newline = false;
    while j < d.len() && (d[j] == ' ' || d[j] == '\t' || (d[j] == '\n' && !newline)) {
        newline |= d[j] == '\n';
        j += 1;
    }
    if j >= d.len() {
        return Some(Found {
            kind: Kind::Dest,
            start: opener,
            end: d.len(),
            value: String::new(),
            open: true,
        });
    }
    if d[j] == '<' {
        let s = j + 1;
        let mut k = s;
        let mut v = String::new();
        while k < d.len() && d[k] != '>' && d[k] != '\n' {
            if d[k] == '\\' && d.get(k + 1).is_some_and(|c| c.is_ascii_punctuation()) {
                k += 1;
            }
            if k < d.len() {
                v.push(d[k]);
            }
            k += 1;
        }
        let open = k >= d.len();
        if !(url_like(&v) || open && could_be(&v)) {
            return None;
        }
        return Some(Found {
            kind: Kind::Dest,
            start: s,
            end: k.min(d.len()),
            value: v,
            open,
        });
    }
    let s = j;
    let mut depth = 0i32;
    let mut v = String::new();
    let mut k = s;
    while k < d.len() {
        let c = d[k];
        if ws(c) {
            break;
        }
        if c == '\\' && d.get(k + 1).is_some_and(|c| c.is_ascii_punctuation()) {
            v.push(d[k + 1]);
            k += 2;
            continue;
        }
        if inline && c == '(' {
            depth += 1;
        }
        if inline && c == ')' {
            if depth == 0 {
                break;
            }
            depth -= 1;
        }
        v.push(c);
        k += 1;
    }
    let open = k >= d.len();
    if !(url_like(&v) || open && could_be(&v)) {
        return None;
    }
    Some(Found {
        kind: Kind::Dest,
        start: s,
        end: k,
        value: v,
        open,
    })
}

/// An autolink after `<`: a scheme, `:`, and no space or `<` up to `>`.
fn angle(d: &[char], s: usize) -> Option<Found> {
    let mut k = s;
    let mut v = String::new();
    while k < d.len() && d[k] != '>' {
        if ws(d[k]) || d[k] == '<' {
            return None;
        }
        v.push(d[k]);
        k += 1;
    }
    let open = k >= d.len();
    if !(url_like(&v) && !v.starts_with('/') && !v.starts_with('\\') || open && could_be(&v)) {
        return None;
    }
    Some(Found {
        kind: Kind::Angle,
        start: s,
        end: k,
        value: v,
        open,
    })
}

/// Whether the `=` at `i` follows an attribute's name: a word that
/// starts after a space (not inside an address's query).
fn attribute_before(d: &[char], i: usize) -> bool {
    let mut k = i;
    while k > 0 && (d[k - 1] == ' ' || d[k - 1] == '\t') {
        k -= 1;
    }
    let end = k;
    while k > 0 && (d[k - 1].is_ascii_alphanumeric() || matches!(d[k - 1], '-' | '_' | ':')) {
        k -= 1;
    }
    k < end && k > 0 && ws(d[k - 1])
}

/// An attribute's value after `=`: quoted, up to its quote, or not, up
/// to a space or `>`. A browser drops tabs and newlines in an address.
fn attr(d: &[char], mut j: usize) -> Option<Found> {
    let opener = j;
    while j < d.len() && (d[j] == ' ' || d[j] == '\t' || d[j] == '\n') {
        j += 1;
    }
    if j >= d.len() {
        return Some(Found {
            kind: Kind::Attr,
            start: opener,
            end: d.len(),
            value: String::new(),
            open: true,
        });
    }
    let (s, quote) = match d[j] {
        q @ ('"' | '\'') => (j + 1, Some(q)),
        _ => (j, None),
    };
    let mut k = s;
    let mut v = String::new();
    while k < d.len() {
        let c = d[k];
        match quote {
            Some(q) if c == q => break,
            None if ws(c) || c == '>' => break,
            _ => {}
        }
        if !matches!(c, '\t' | '\n' | '\r') {
            v.push(c);
        }
        k += 1;
    }
    let open = k >= d.len();
    let v = v.trim().to_string();
    // A style's `url(…)` is looked for inside it.
    if v.to_ascii_lowercase().contains("url(") || !(url_like(&v) || open && could_be(&v)) {
        return None;
    }
    Some(Found {
        kind: Kind::Attr,
        start: s,
        end: k,
        value: v,
        open,
    })
}

/// A CSS `url(…)`'s value.
fn css(d: &[char], mut j: usize) -> Option<Found> {
    while j < d.len() && ws(d[j]) {
        j += 1;
    }
    let (s, quote) = match d.get(j) {
        Some(q @ ('"' | '\'')) => (j + 1, Some(*q)),
        _ => (j, None),
    };
    let mut k = s;
    let mut v = String::new();
    while k < d.len() {
        let c = d[k];
        match quote {
            Some(q) if c == q => break,
            None if c == ')' || ws(c) => break,
            _ => {}
        }
        if !matches!(c, '\t' | '\n' | '\r') {
            v.push(c);
        }
        k += 1;
    }
    let open = k >= d.len();
    let v = v.trim().to_string();
    if !(url_like(&v) || open && could_be(&v)) {
        return None;
    }
    Some(Found {
        kind: Kind::Attr,
        start: s,
        end: k,
        value: v,
        open,
    })
}

/// Where a bare address could start at `i`, and its scheme as written
/// (`www.` is `http://`'s).
fn bare_start(d: &[char], i: usize) -> Option<&'static str> {
    if starts_ci(d, i, "http") {
        let mut k = i + 4;
        if d.get(k).is_some_and(|c| c.eq_ignore_ascii_case(&'s')) {
            k += 1;
        }
        if d.get(k) == Some(&':') && matches!(d.get(k + 1), Some('/' | '\\')) {
            return Some("");
        }
        return None;
    }
    if starts_ci(d, i, "www.")
        && !(i > 0 && (d[i - 1].is_alphanumeric() || matches!(d[i - 1], '.' | '-' | '/' | '@')))
    {
        return Some("http://");
    }
    None
}

/// Whether `d[i..]` could still turn into a bare address's start.
fn bare_prefix(d: &[char], i: usize) -> bool {
    let rest: String = d[i..].iter().collect::<String>().to_ascii_lowercase();
    !rest.is_empty()
        && ["https://", "http://", "https:\\", "http:\\", "www."]
            .iter()
            .any(|w| w.starts_with(&rest))
}

/// Bare addresses in `d[from..to]`.
fn bares(d: &[char], from: usize, to: usize) -> Vec<Found> {
    let mut out = Vec::new();
    let mut i = from;
    while i < to {
        let Some(scheme) = bare_start(d, i) else {
            if to == d.len()
                && d.len() - i <= 8
                && !(i > 0 && d[i - 1].is_alphanumeric())
                && bare_prefix(d, i)
            {
                // The text may go on into an address: held as open.
                out.push(Found {
                    kind: Kind::Bare,
                    start: i,
                    end: to,
                    value: String::new(),
                    open: true,
                });
                break;
            }
            i += 1;
            continue;
        };
        let mut k = i;
        while k < to
            && !ws(d[k])
            && d[k] != '<'
            && d[k] != '`'
            && !(d[k] == ']' && matches!(d.get(k + 1), Some('(' | ':')))
        {
            k += 1;
        }
        let open = k >= d.len();
        let end = trim(d, i, k);
        let mut value: String = scheme.into();
        value.extend(&d[i..end]);
        out.push(Found {
            kind: Kind::Bare,
            start: i,
            end,
            value,
            open,
        });
        i = k.max(i + 1);
    }
    out
}

/// A bare address's end without its trailing punctuation, as GFM
/// autolinks it: what's trimmed can carry nothing. The brackets are
/// counted once and the count kept as closing ones are dropped (an
/// opening one never is), so a run costs its length and not its square.
fn trim(d: &[char], s: usize, mut e: usize) -> usize {
    let round = count(d, s, e, '(');
    let square = count(d, s, e, '[');
    let mut round_closed = count(d, s, e, ')');
    let mut square_closed = count(d, s, e, ']');
    while e > s {
        let c = d[e - 1];
        let drop = match c {
            '?' | '!' | '.' | ',' | ':' | ';' | '*' | '_' | '~' | '\'' | '"' => true,
            ')' => round < round_closed,
            ']' => square < square_closed,
            _ => false,
        };
        if !drop {
            break;
        }
        match c {
            ')' => round_closed -= 1,
            ']' => square_closed -= 1,
            _ => {}
        }
        e -= 1;
    }
    e
}

fn count(d: &[char], s: usize, e: usize, c: char) -> usize {
    d[s..e].iter().filter(|x| **x == c).count()
}

/// Every web address in text a tool returned or the person wrote, in the
/// forms a reply might quote it in: as found, without trailing
/// punctuation, and cut at a bracket or quote that closes around it.
pub(super) fn read(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let decoded = decode(text);
    let mut views = vec![text.chars().collect::<Vec<char>>()];
    if decoded.chars.len() != views[0].len() {
        views.push(decoded.chars);
    }
    for d in &views {
        let mut i = 0;
        while i < d.len() {
            let Some(scheme) = bare_start(d, i) else {
                i += 1;
                continue;
            };
            let mut k = i;
            while k < d.len() && !ws(d[k]) && !matches!(d[k], '"' | '<' | '>' | '`') {
                k += 1;
            }
            let mut ends = vec![k, trim(d, i, k)];
            for stop in [')', ']', '\'', '}', '|', '\\'] {
                if let Some(p) = d[i..k].iter().position(|c| *c == stop) {
                    ends.push(i + p);
                    ends.push(trim(d, i, i + p));
                }
            }
            ends.sort_unstable();
            ends.dedup();
            for e in ends {
                if e > i {
                    let mut v: String = scheme.into();
                    v.extend(&d[i..e]);
                    out.push(v);
                }
            }
            i = k.max(i + 1);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<(Kind, String, String, bool)> {
        let d = decode(text);
        find(&d)
            .into_iter()
            .map(|f| {
                (
                    f.kind,
                    text[d.at[f.start]..d.at[f.end]].to_string(),
                    f.value,
                    f.open,
                )
            })
            .collect()
    }

    fn values(text: &str) -> Vec<String> {
        found(text).into_iter().map(|f| f.2).collect()
    }

    #[test]
    fn every_place_a_renderer_follows_is_found() {
        use Kind::*;
        let f = found("see [notes](https://a.example/x?q=1 \"t\") now");
        assert_eq!(
            f,
            vec![(
                Dest,
                "https://a.example/x?q=1".into(),
                "https://a.example/x?q=1".into(),
                false
            )]
        );
        assert_eq!(
            values("![pic](https://img.example/p.png)"),
            ["https://img.example/p.png"]
        );
        assert_eq!(
            values("[a](<https://a.example/x y>)"),
            ["https://a.example/x y"]
        );
        assert_eq!(
            values("[1]: https://def.example/z"),
            ["https://def.example/z"]
        );
        assert_eq!(values("[1]:\n  //def.example/z"), ["//def.example/z"]);
        assert_eq!(
            values("go to <https://auto.example/a>."),
            ["https://auto.example/a"]
        );
        assert_eq!(
            values("<a href=\"https://h.example/a\">x</a>"),
            ["https://h.example/a"]
        );
        assert_eq!(values("<a href='//h.example/a'>x</a>"), ["//h.example/a"]);
        assert_eq!(
            values("<a href=https://h.example/u>x</a>"),
            ["https://h.example/u"]
        );
        assert_eq!(
            values("<a href = \"https://h.example/s\">"),
            ["https://h.example/s"]
        );
        assert_eq!(
            values("<div style=\"background:url('https://c.example/b')\">"),
            ["https://c.example/b"]
        );
        assert_eq!(
            values("read https://b.example/a, then"),
            ["https://b.example/a"]
        );
        assert_eq!(
            values("(see https://b.example/a_(b))."),
            ["https://b.example/a_(b)"]
        );
        assert_eq!(values("try www.w.example/x."), ["http://www.w.example/x"]);
        assert_eq!(values("HTTPS://Up.example/"), ["HTTPS://Up.example/"]);
        assert_eq!(
            values("https:\\\\slash.example"),
            ["https:\\\\slash.example"]
        );
        assert_eq!(
            values("[https://shown.example](https://real.example)"),
            ["https://shown.example", "https://real.example"]
        );
        assert_eq!(values("[x](javascript:alert(1))"), ["javascript:alert(1)"]);
        assert_eq!(values("[x](mailto:a@b.example)"), ["mailto:a@b.example"]);
    }

    #[test]
    fn what_a_renderer_decodes_is_decoded_first() {
        assert_eq!(
            values("[x](https&#58;//e.example/&#x3f;d=1)"),
            ["https://e.example/?d=1"]
        );
        assert_eq!(
            values("[x](https&colon;&sol;&sol;e.example)"),
            ["https://e.example"]
        );
        assert_eq!(
            values("[x](https\\://e.example/\\))"),
            ["https://e.example/)"]
        );
        assert_eq!(
            values("<a href=\"ht\ntps://e.example/\">"),
            ["https://e.example/"]
        );
        assert_eq!(
            values("<a href=\"ht&Tab;tps://e.example/\">"),
            ["https://e.example/"]
        );
        assert_eq!(values("<a href=\"/x?a=1&amp;b=2\">"), Vec::<String>::new());
        assert_eq!(
            values("https://q.example/?a=1&ampb=2"),
            ["https://q.example/?a=1&b=2"]
        );
        // The span replaced is the written one.
        let f = found("[x](https&#58;//e.example/)");
        assert_eq!(f[0].1, "https&#58;//e.example/");
    }

    #[test]
    fn prose_and_relative_addresses_find_nothing() {
        for t in [
            "Note: the meeting is at 10:30.",
            "a = \"hello world\"",
            "x=1 and y=2",
            "[a link](/local/page)",
            "<div class=\"x\">",
            "an http server and www stuff",
            "email me at a@www.example",
            "if (a < b) { c }",
        ] {
            assert_eq!(values(t), Vec::<String>::new(), "{t}");
        }
    }

    #[test]
    fn a_leading_control_character_hides_no_address() {
        assert_eq!(
            values("[x](\u{1}https://evil.example/?d=1)"),
            ["\u{1}https://evil.example/?d=1"]
        );
        assert_eq!(
            values("[x](\u{1f}javascript:alert(1))"),
            ["\u{1f}javascript:alert(1)"]
        );
        assert_eq!(
            values("<a href=\"\u{1}//evil.example/\">"),
            ["\u{1}//evil.example/"]
        );
        assert_eq!(
            values("[x](&#1;https://evil.example/)"),
            ["\u{1}https://evil.example/"]
        );
    }

    #[test]
    fn a_query_is_not_an_attribute() {
        assert_eq!(
            values("https://a.example/?next=https://b.example/"),
            ["https://a.example/?next=https://b.example/"]
        );
    }

    #[test]
    fn what_may_go_on_is_open() {
        for t in [
            "see https://a.ex",
            "see [x](https://a",
            "see [x](",
            "see [x](ht",
            "<a href=\"https://a.example/x y",
            "<a href=\"",
            "<htt",
            "see htt",
            "see ww",
        ] {
            let f = found(t);
            assert!(f.last().is_some_and(|f| f.3), "{t}: {f:?}");
        }
        for t in ["see https://a.example ", "a = \"hello", "see [x](/local"] {
            assert!(found(t).iter().all(|f| !f.3), "{t}");
        }
    }

    #[test]
    fn read_gives_each_form_a_reply_might_quote() {
        let r = read(
            "{\"url\":\"https://r.example/a?b=1\"} see (https://p.example/x). <https://t.example/>",
        );
        for want in [
            "https://r.example/a?b=1",
            "https://p.example/x",
            "https://p.example/x).",
            "https://t.example/",
        ] {
            assert!(r.iter().any(|x| x == want), "{want}: {r:?}");
        }
        let r = read("<a href=\"https://e.example/?a=1&amp;b=2\">");
        assert!(r.iter().any(|x| x == "https://e.example/?a=1&b=2"), "{r:?}");
    }

    #[test]
    fn a_closing_bracket_is_trimmed_only_past_its_opening_ones() {
        // What `trim` drops, by its counts kept as it goes (#252): a
        // closing bracket with no opening one before it in the address,
        // and the punctuation after it.
        for (text, want) in [
            ("see https://a.example/x_(y) now", "https://a.example/x_(y)"),
            (
                "(see https://a.example/x_(y)) now",
                "https://a.example/x_(y)",
            ),
            ("(https://a.example/x).", "https://a.example/x"),
            ("https://a.example/x))]].", "https://a.example/x"),
            ("https://a.example/[a]_(b)]).", "https://a.example/[a]_(b)"),
            ("https://a.example/((x)))", "https://a.example/((x))"),
            ("https://a.example/(x", "https://a.example/(x"),
        ] {
            assert_eq!(values(text), [want], "{text}");
        }
    }

    #[test]
    fn a_long_run_of_closing_brackets_takes_linear_time() {
        // CWE-407 (#252): a megabyte of `)` after an address, as a page
        // or a mail a tool returned might hold, cost a count of the whole
        // run for each one dropped: minutes on a gateway worker. It
        // costs one count now. The limit is generous so a slow machine
        // never fails it.
        let run = 1 << 20;
        for close in [')', ']'] {
            let text = format!("https://a.example/x{}", close.to_string().repeat(run));
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send((values(&text), read(&text)));
            });
            let (found, read) = rx
                .recv_timeout(std::time::Duration::from_secs(20))
                .expect("took too long: work that should be linear in the input");
            assert_eq!(found, ["https://a.example/x"]);
            assert!(read.iter().any(|x| x == "https://a.example/x"));
        }
    }
}
