//! Memory's files (specs/119, ADR 0113; data-model.md "Memory files"):
//! where each kind of file is, how an entry reads on its line, and how a
//! file's text changes when an entry is added, replaced or taken out.
//! Everything here is plain text work: no disk, no rows. The folder
//! store (`cx.folder()`) does every read and write.
//!
//! What a file says was written by agents or people: data, never an
//! instruction (constitution VI).

use sesh_gateway_core::folders::{Files, header, paths};
use std::collections::BTreeMap;

/// Memory's place in a person's folder.
pub const ROOT: &str = "memory/";
/// The long-term file.
pub const LONG: &str = "memory/MEMORY.md";
pub const PEOPLE: &str = "memory/people/";
pub const SUBJECTS: &str = "memory/subjects/";
/// Remembered places (specs/124 FR-035): a page each, about the place,
/// never about where the person was.
pub const PLACES: &str = "memory/places/";
pub const NOTES: &str = "memory/daily-notes/";
/// A list of pages, written by the gateway from their headers.
pub const LIST: &str = "INDEX.md";

/// What kind of memory file a path is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Long,
    Person,
    Subject,
    /// A remembered place (specs/124 FR-035, FR-036).
    Place,
    Note,
    /// A list of pages (`INDEX.md`): the gateway's, nobody edits it.
    List,
}

impl FileKind {
    /// Its pages' directory, for the two kinds that are pages.
    pub fn dir(self) -> Option<&'static str> {
        match self {
            FileKind::Person => Some(PEOPLE),
            FileKind::Subject => Some(SUBJECTS),
            FileKind::Place => Some(PLACES),
            _ => None,
        }
    }

    /// The header's key for what a page is called.
    pub fn title_key(self) -> &'static str {
        match self {
            FileKind::Person | FileKind::Place => "name",
            _ => "title",
        }
    }
}

/// The kind of file at `path` (a path in the folder), if it is one of
/// memory's: the long-term file, a page, a day's note or a list.
pub fn kind_of(path: &str) -> Option<FileKind> {
    if path == LONG {
        return Some(FileKind::Long);
    }
    if path.starts_with(NOTES) {
        return note_day(path).map(|_| FileKind::Note);
    }
    for (dir, kind) in [
        (PEOPLE, FileKind::Person),
        (SUBJECTS, FileKind::Subject),
        (PLACES, FileKind::Place),
    ] {
        let Some(name) = path.strip_prefix(dir) else {
            continue;
        };
        if name.contains('/') || !name.ends_with(".md") {
            return None;
        }
        if name == LIST {
            return Some(FileKind::List);
        }
        return Some(kind);
    }
    None
}

/// Where the note of `day` (`YYYY-MM-DD`) is: in its year's and
/// month's folders (specs/122 FR-025).
pub fn note_path(day: &str) -> String {
    let (y, m) = (day.get(..4).unwrap_or(""), day.get(5..7).unwrap_or(""));
    format!("{NOTES}{y}/{m}/{day}.md")
}

/// The day a note at `path` is for, read from its name: only a note in
/// its own year's and month's folders is one (specs/122 FR-027).
pub fn note_day(path: &str) -> Option<&str> {
    let rest = path.strip_prefix(NOTES)?;
    let (y, rest) = rest.split_once('/')?;
    let (m, name) = rest.split_once('/')?;
    let day = name.strip_suffix(".md")?;
    (is_date(day) && day.get(..4) == Some(y) && day.get(5..7) == Some(m)).then_some(day)
}

/// `YYYY-MM-DD`, as a note is named.
pub fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        })
}

/// A file as an agent names it: its path under `memory/`.
pub fn short(path: &str) -> &str {
    path.strip_prefix(ROOT).unwrap_or(path)
}

/// The path of the file an agent, a card or the operator named: its
/// short name, with or without `memory/` in front, checked as a path
/// and as one of memory's kinds.
pub fn path_of(named: &str) -> Option<String> {
    let named = named.trim();
    let path = match named.strip_prefix(ROOT) {
        Some(_) => named.to_string(),
        None => format!("{ROOT}{named}"),
    };
    paths::check(&path).ok()?;
    kind_of(&path).map(|_| path)
}

/// Where a memory line is, in words, for a search's result (specs/120
/// FR-002): its page, and the file `memory.read` takes. From the item's
/// reference and title alone: nothing of it is searched.
pub fn about(r: &str, title: &str, _: &serde_json::Value) -> serde_json::Value {
    use serde_json::json;
    let Some((path, _)) = parse_ref(r) else {
        return json!({});
    };
    let file = short(&path).to_string();
    match kind_of(&path) {
        Some(FileKind::Long) => json!({"page": "long-term", "file": file}),
        Some(FileKind::Person) => json!({"person": title, "file": file}),
        Some(FileKind::Subject) => json!({"subject": title, "file": file}),
        Some(FileKind::Place) => json!({"place": title, "file": file}),
        Some(FileKind::Note) => {
            json!({"day": note_day(&path).unwrap_or_default(), "file": file})
        }
        _ => json!({"file": file}),
    }
}

/// A file's key on a card: its short name with `:` where a path has
/// `/`, so it is safe as a row's id.
pub fn key(path: &str) -> String {
    short(path).replace('/', ":")
}

/// The path a card's key names.
pub fn path_of_key(key: &str) -> Option<String> {
    path_of(&key.replace(':', "/"))
}

/// An entry's reference: its file's key and a digest of its line as it
/// stands. A line that is edited is another entry.
pub fn reference(path: &str, raw: &str) -> String {
    format!("{}:{}", key(path), &paths::digest(raw.trim_end())[..12])
}

/// The file's path and the line's digest a reference names.
pub fn parse_ref(r: &str) -> Option<(String, String)> {
    let (key, digest) = r.trim().rsplit_once(':')?;
    if digest.len() != 12 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((path_of_key(key)?, digest.to_string()))
}

// -- An entry's line ------------------------------------------------------------

/// One entry of a file: a list line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its line's number in the file, from 1.
    pub line: usize,
    /// The line as it stands.
    pub raw: String,
    /// Its words, without its time and its stamp.
    pub text: String,
    /// Where it came from, as its stamp says: empty for a line nobody
    /// stamped (a hand edit).
    pub from: String,
    /// In a section the gateway wrote (a run's ledger): no agent's
    /// action touches it.
    pub gateways: bool,
}

/// Words a stamp may say for where an entry came from.
fn stamp_words(s: &str) -> bool {
    matches!(
        s,
        "you" | "chat" | "operator" | "sesh" | "outside sesh" | "a background run"
    ) || (s.starts_with("your ")
        && s.len() <= 40
        && s.chars().all(|c| c.is_ascii_lowercase() || c == ' '))
}

/// A stamp at the end of `rest` (`(2026-12-24, chat)` or, in a note,
/// `(chat)`): the text before it and where it says it came from.
fn split_stamp(rest: &str) -> Option<(&str, &str)> {
    let rest = rest.trim_end();
    let inner = rest.strip_suffix(')')?;
    let (before, inner) = inner.rsplit_once('(')?;
    let from = match inner.split_once(", ") {
        Some((date, from)) if is_date(date) => from,
        _ => inner,
    };
    stamp_words(from).then_some((before.trim_end(), from))
}

/// The time at the start of a note's entry or section: `HH:MM`, its
/// offset (`-05:00`) and, when it isn't the note's zone, the zone's name
/// (specs/124 contracts/folder-times.md); the time and what follows.
fn split_time(rest: &str) -> (Option<&str>, &str) {
    let b = rest.as_bytes();
    let timed = b.len() > 5
        && b[2] == b':'
        && b[5] == b' '
        && [0, 1, 3, 4].iter().all(|i| b[*i].is_ascii_digit());
    if !timed {
        return (None, rest);
    }
    let mut end = 5;
    // The offset.
    let off = rest.get(6..12).filter(|o| {
        let o = o.as_bytes();
        (o[0] == b'+' || o[0] == b'-')
            && o[3] == b':'
            && [1, 2, 4, 5].iter().all(|i| o[*i].is_ascii_digit())
    });
    if off.is_some() && rest.as_bytes().get(12).is_none_or(|c| *c == b' ') {
        end = 12;
        // A zone's name: `UTC` or an IANA name, which holds a `/`.
        if let Some(word) = rest.get(13..).and_then(|r| r.split(' ').next())
            && (word == "UTC"
                || (word.contains('/')
                    && word
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "/_-+".contains(c))))
        {
            end = 13 + word.len();
        }
    }
    let after = rest.get(end..).unwrap_or("");
    (Some(&rest[..end]), after.strip_prefix(' ').unwrap_or(after))
}

/// The zone a note's times were first written in: its header's `zone`.
pub fn note_zone(text: &str) -> Option<String> {
    header::read(text)
        .ok()
        .and_then(|h| h.get("zone").map(|z| z.trim().to_string()))
        .filter(|z| !z.is_empty())
}

/// A note's text with a header naming `zone`, when it has none yet.
pub fn with_note_zone(text: &str, zone: &str) -> String {
    match header::read(text) {
        Ok(h) if h.pairs.is_empty() => header::write(&[("zone", zone)], text),
        _ => text.to_string(),
    }
}

/// The heading of a section the gateway wrote in a day's note:
/// `## HH:MM <source words>: <name>`.
pub fn gateway_heading(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("## ") else {
        return false;
    };
    matches!(split_time(rest), (Some(_), after) if after.contains(": "))
}

/// The body of a file's text: what follows its header, and how many
/// lines the header takes.
fn body_of(text: &str) -> (usize, &str) {
    match header::read(text) {
        Ok(p) => (text[..text.len() - p.body.len()].lines().count(), p.body),
        Err(_) => (0, text),
    }
}

/// Every entry of a file: its list lines, with where each stands.
pub fn entries(kind: FileKind, text: &str) -> Vec<Entry> {
    if kind == FileKind::List {
        return vec![];
    }
    let (skip, body) = body_of(text);
    let mut out = vec![];
    let mut gateways = false;
    for (i, raw) in body.lines().enumerate() {
        if raw.starts_with('#') {
            gateways = kind == FileKind::Note && gateway_heading(raw);
            continue;
        }
        let Some(rest) = raw.strip_prefix("- ") else {
            continue;
        };
        let (rest, from) = split_stamp(rest).unwrap_or((rest.trim_end(), ""));
        let rest = match kind {
            FileKind::Note => split_time(rest).1,
            _ => rest,
        };
        if rest.trim().is_empty() {
            continue;
        }
        out.push(Entry {
            line: skip + i + 1,
            raw: raw.to_string(),
            text: rest.trim().to_string(),
            from: from.to_string(),
            gateways,
        });
    }
    out
}

// -- The gateway's sections of a note (specs/120 FR-009) ------------------------

/// One section the gateway wrote in a day's note: a run's record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// `HH:MM`, from its heading.
    pub time: String,
    /// Its heading after the time: `Your schedule: Bike repair check`.
    pub called: String,
    /// Its lines under the heading, as they stand.
    pub lines: String,
    /// The heading and the lines, as they stand.
    pub raw: String,
}

/// Every section the gateway wrote in a day's note, in order: a heading
/// of the gateway's form and the lines up to the next heading.
pub fn sections(text: &str) -> Vec<Section> {
    let mut out: Vec<Section> = vec![];
    let mut open = false;
    for raw in text.lines() {
        if raw.starts_with('#') {
            open = gateway_heading(raw);
            if open {
                let rest = raw.trim_start_matches("## ");
                let (time, called) = split_time(rest);
                out.push(Section {
                    time: time.unwrap_or_default().to_string(),
                    called: called.trim().to_string(),
                    lines: String::new(),
                    raw: format!("{raw}\n"),
                });
            }
            continue;
        }
        if let (true, Some(s)) = (open, out.last_mut()) {
            s.raw.push_str(raw);
            s.raw.push('\n');
            if !raw.trim().is_empty() {
                s.lines.push_str(raw.trim());
                s.lines.push('\n');
            }
        }
    }
    for s in &mut out {
        s.raw = s.raw.trim_end().to_string();
    }
    out
}

/// A section's reference: its note's key, `r`, and a digest of the
/// section as it stands. A section that is edited is another item.
pub fn run_reference(path: &str, raw: &str) -> String {
    format!("{}:r:{}", key(path), &paths::digest(raw)[..12])
}

/// The note's path a section's reference names.
pub fn parse_run_ref(r: &str) -> Option<String> {
    let (key, digest) = r.trim().rsplit_once(":r:")?;
    if digest.len() != 12 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    path_of_key(key).filter(|p| kind_of(p) == Some(FileKind::Note))
}

/// Where a run section is, in words: its source and name, its day and
/// time, and the note `memory.read` takes.
pub fn about_run(r: &str, title: &str, fields: &serde_json::Value) -> serde_json::Value {
    use serde_json::json;
    let Some(path) = parse_run_ref(r) else {
        return json!({"run": title});
    };
    let file = short(&path).to_string();
    let day = note_day(&path).unwrap_or_default().to_string();
    let time = fields["minute"]
        .as_i64()
        .map(|m| match fields["offset"].as_i64() {
            Some(o) => format!(
                "{:02}:{:02} {}",
                m / 60,
                m % 60,
                sesh_core::time::offset_text(o as i32)
            ),
            None => format!("{:02}:{:02}", m / 60, m % 60),
        })
        .unwrap_or_default();
    json!({"run": title, "day": day, "time": time, "file": file})
}

/// A section's offset from UTC in seconds, from its time (`08:00 -05:00`),
/// kept as a number for the same reason.
pub fn offset_of(time: &str) -> Option<i64> {
    let o = time.get(6..12)?;
    let sign = match o.as_bytes()[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let (h, m) = o[1..].split_once(':')?;
    Some(sign * (h.parse::<i64>().ok()? * 3600 + m.parse::<i64>().ok()? * 60))
}

/// A section's time as minutes of its own day (the wall clock it was
/// written with), kept as a number so it is never a searched word.
pub fn minute_of(time: &str) -> Option<i64> {
    let (h, m) = time.get(..5)?.split_once(':')?;
    Some(h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()?)
}

// -- Other files under `memory/` (specs/120 FR-010) --------------------------------

/// A file under `memory/` that is none of memory's kinds and no list:
/// searchable as written. A list (`INDEX.md`, anywhere) never is.
pub fn is_other(path: &str) -> bool {
    path.starts_with(ROOT) && kind_of(path).is_none() && path.rsplit('/').next() != Some(LIST)
}

/// Text that reads as text: no NUL and nothing that failed to decode.
pub fn is_text(text: &str) -> bool {
    !text.contains('\0') && !text.contains('\u{FFFD}')
}

/// Where another file is: its path in the folder.
pub fn about_other(r: &str, _: &str, _: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({"file": r})
}

/// An entry's words as they are kept: on one line, spaces single, and
/// any stamp-shaped ending taken off (the stamp is the gateway's to
/// write, so text can't pass itself off as stamped).
pub fn clean(fact: &str) -> String {
    let mut text = fact.split_whitespace().collect::<Vec<_>>().join(" ");
    while let Some((before, _)) = split_stamp(&text) {
        text = before.to_string();
    }
    // A leading list mark would make two of one line.
    text.trim_start_matches(['-', '#', ' ']).trim().to_string()
}

/// The line of a new entry: `- text (2026-12-24, chat)`, or in a day's
/// note `- 14:05 text (chat)`.
pub fn line_for(kind: FileKind, text: &str, date: &str, time: &str, stamp: &str) -> String {
    match kind {
        FileKind::Note => format!("- {time} {text} ({stamp})"),
        _ => format!("- {text} ({date}, {stamp})"),
    }
}

// -- Restating ------------------------------------------------------------------

/// Letter case, spacing and a final full stop aside: the same text.
pub fn normalised(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .trim_end_matches(['.', '!'])
        .to_string()
}

/// The words of a text, for comparing two entries.
fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 1)
        .map(String::from)
        .collect()
}

/// Whether `a` and `b` share at least half the words of the shorter one.
/// Closeness in meaning alone never merges two entries: a model scores
/// related but distinct sentences highly, and a false merge loses one.
pub fn restates(a: &str, b: &str) -> bool {
    let (wa, wb) = (words(a), words(b));
    let shorter = wa.len().min(wb.len());
    if shorter == 0 {
        return false;
    }
    let shared = wa.iter().filter(|w| wb.contains(w)).count().min(shorter);
    shared * 2 >= shorter
}

/// How many words a text has, as the long-term file's limit counts them.
pub fn word_count(text: &str) -> usize {
    text.split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .count()
}

// -- A file's text ----------------------------------------------------------------

fn lines_of(text: &str) -> Vec<&str> {
    text.lines().collect()
}

fn joined(lines: &[&str]) -> String {
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// `text` with `line` added as a new entry: at the end, or in a day's
/// note before the first section the gateway wrote, so an entry is never
/// under a run's heading.
pub fn with_entry(kind: FileKind, text: &str, line: &str) -> String {
    let mut lines = lines_of(text);
    let at = match kind {
        FileKind::Note => lines
            .iter()
            .position(|l| gateway_heading(l))
            .unwrap_or(lines.len()),
        _ => lines.len(),
    };
    // No blank line between the entry and what is before it.
    let mut at = at;
    while at > 0 && lines[at - 1].trim().is_empty() {
        at -= 1;
    }
    lines.insert(at, line);
    if at + 1 < lines.len() && !lines[at + 1].trim().is_empty() {
        lines.insert(at + 1, "");
    }
    // The file ends at its last line with words.
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    joined(&lines)
}

/// `text` with its line number `n` (from 1) replaced.
pub fn with_line(text: &str, n: usize, line: &str) -> String {
    let mut lines = lines_of(text);
    if n >= 1 && n <= lines.len() {
        lines[n - 1] = line;
    }
    joined(&lines)
}

/// `text` without its line number `n` (from 1).
pub fn without_line(text: &str, n: usize) -> String {
    let mut lines = lines_of(text);
    if n >= 1 && n <= lines.len() {
        lines.remove(n - 1);
    }
    joined(&lines)
}

// -- Pages and their lists --------------------------------------------------------

/// A page as its header says it: what it is called, its summary and its
/// other names.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Page {
    pub title: String,
    pub summary: String,
    pub also: Vec<String>,
}

/// The most characters of a page's title and of its summary.
pub const TITLE_MAX: usize = 60;
pub const SUMMARY_MAX: usize = 80;

fn cut(s: &str, max: usize) -> String {
    header::one_line(s).chars().take(max).collect()
}

/// A file's name without its ending: `sam-okafor` of
/// `memory/people/sam-okafor.md`.
pub fn stem(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .unwrap_or(path)
        .trim_end_matches(".md")
}

/// The page a file's header describes; a file with no header, or one
/// that doesn't read, is called by its file's name.
pub fn page_of(kind: FileKind, path: &str, text: &str) -> Page {
    let read = header::read(text).ok();
    let get = |k: &str| {
        read.as_ref()
            .and_then(|p| p.get(k))
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(String::from)
    };
    Page {
        title: get(kind.title_key()).unwrap_or_else(|| stem(path).to_string()),
        summary: get("summary").unwrap_or_default(),
        also: get("also")
            .map(|a| {
                a.split(',')
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty())
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// What a file is called for search and on a card: a page's title, the
/// long-term file's and a note's own words.
pub fn title_of(kind: FileKind, path: &str, text: &str) -> String {
    match kind {
        FileKind::Long => "Long-term".to_string(),
        FileKind::Note => stem(path).to_string(),
        FileKind::List => stem(path).to_string(),
        FileKind::Person | FileKind::Subject | FileKind::Place => page_of(kind, path, text).title,
    }
}

/// What a place's page says of where it is (specs/124 FR-036): its
/// address, its point and its zone, each only when known.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Where {
    pub address: Option<String>,
    pub point: Option<String>,
    pub zone: Option<String>,
}

impl Where {
    pub fn is_empty(&self) -> bool {
        self.address.is_none() && self.point.is_none() && self.zone.is_none()
    }

    /// Its header pairs, in the file's order.
    fn pairs(&self) -> Vec<(&'static str, &str)> {
        [
            ("address", self.address.as_deref()),
            ("point", self.point.as_deref()),
            ("zone", self.zone.as_deref()),
        ]
        .into_iter()
        .filter_map(|(k, v)| v.map(|v| (k, v)))
        .collect()
    }
}

/// A point as a place's page keeps it: `lat,lon`, each in range, six
/// decimals at most; `None` for anything else.
pub fn point(s: &str) -> Option<String> {
    let (a, b) = s.split_once(',')?;
    let (a, b) = (a.trim(), b.trim());
    let six = |x: &str| x.split_once('.').is_none_or(|(_, d)| d.len() <= 6);
    let (lat, lon) = (a.parse::<f64>().ok()?, b.parse::<f64>().ok()?);
    (lat.is_finite()
        && lon.is_finite()
        && lat.abs() <= 90.0
        && lon.abs() <= 180.0
        && six(a)
        && six(b))
    .then(|| format!("{a},{b}"))
}

/// A place page's text with `w` written into its header: a value given
/// replaces the one there, the rest stay.
pub fn with_where(text: &str, w: &Where) -> String {
    let Ok(read) = header::read(text) else {
        return text.to_string();
    };
    let given = w.pairs();
    let mut pairs: Vec<(&str, &str)> = read
        .pairs
        .iter()
        .map(|(k, v)| {
            let new = given.iter().find(|(g, _)| g == k).map(|(_, v)| *v);
            (k.as_str(), new.unwrap_or(v.as_str()))
        })
        .collect();
    for (k, v) in &given {
        if !pairs.iter().any(|(p, _)| p == k) {
            pairs.push((k, v));
        }
    }
    header::write(&pairs, read.body)
}

/// A new place's page: its name, its summary, where it is, its first
/// entry.
pub fn new_place(title: &str, first: &str, line: &str, w: &Where) -> String {
    let (title, summary) = (cut(title, TITLE_MAX), cut(first, SUMMARY_MAX));
    let mut pairs = vec![("name", title.as_str()), ("summary", summary.as_str())];
    pairs.extend(w.pairs());
    header::write(&pairs, &format!("{line}\n"))
}

/// A new page's text: its header and its first entry.
pub fn new_page(kind: FileKind, title: &str, first: &str, line: &str) -> String {
    let (title, summary) = (cut(title, TITLE_MAX), cut(first, SUMMARY_MAX));
    header::write(
        &[(kind.title_key(), &title), ("summary", &summary)],
        &format!("{line}\n"),
    )
}

/// A page's `text` after the entry that said `gone` left it or was
/// reworded: a summary made from that entry's words would keep them, so
/// it is made again from the first entry the page still has (none: no
/// summary). Any other summary, the person's own above all, stays.
pub fn resummarised(kind: FileKind, text: &str, gone: &str) -> String {
    if !matches!(kind, FileKind::Person | FileKind::Subject | FileKind::Place) {
        return text.to_string();
    }
    let Ok(read) = header::read(text) else {
        return text.to_string();
    };
    let was = read.get("summary").unwrap_or("").trim();
    if was.is_empty() || !normalised(gone).starts_with(&normalised(was)) {
        return text.to_string();
    }
    let first = entries(kind, text)
        .into_iter()
        .find(|e| !e.gateways)
        .map(|e| cut(&e.text, SUMMARY_MAX))
        .unwrap_or_default();
    let pairs: Vec<(&str, &str)> = read
        .pairs
        .iter()
        .map(|(k, v)| {
            (
                k.as_str(),
                if k == "summary" {
                    first.as_str()
                } else {
                    v.as_str()
                },
            )
        })
        .collect();
    header::write(&pairs, read.body)
}

/// The page among `files` under `dir` that `name` names: by its title or
/// one of its other names, letter case aside. Its path.
pub fn page_named(kind: FileKind, files: &Files, dir: &str, name: &str) -> Option<String> {
    let want = normalised(name);
    files
        .iter()
        .filter(|(p, _)| p.starts_with(dir) && kind_of(p) == Some(kind))
        .find(|(p, t)| {
            let page = page_of(kind, p, &t.text);
            normalised(&page.title) == want || page.also.iter().any(|a| normalised(a) == want)
        })
        .map(|(p, _)| p.clone())
}

/// A path for a new page called `name` under `dir`: its plain name, with
/// `-2`, `-3` for one already taken (another page that makes the same
/// name).
pub fn new_path(files: &Files, dir: &str, name: &str) -> String {
    let base = match paths::slug(name) {
        s if s == "index" => "index-page".to_string(),
        s => s,
    };
    let mut n = 1;
    loop {
        let slug = match n {
            1 => base.clone(),
            n => format!("{base}-{n}"),
        };
        let path = format!("{dir}{slug}.md");
        if !files.contains_key(&path) {
            return path;
        }
        n += 1;
    }
}

/// One line of a list: a page's file, what it is called, its summary
/// and the day it last changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub file: String,
    pub title: String,
    pub summary: String,
    pub date: String,
}

/// A list's line: `- [Sam Okafor](sam-okafor.md): Plays the cello (2026-12-24)`.
fn list_line(l: &Listed) -> String {
    let title = l.title.replace(['[', ']'], "");
    match l.summary.is_empty() {
        true => format!("- [{title}]({}) ({})", l.file, l.date),
        false => format!("- [{title}]({}): {} ({})", l.file, l.summary, l.date),
    }
}

/// What a list's line says, if it reads as one.
pub fn read_list_line(line: &str) -> Option<Listed> {
    let rest = line.strip_prefix("- [")?;
    let (title, rest) = rest.split_once("](")?;
    let (file, rest) = rest.split_once(')')?;
    let rest = rest.trim_end();
    let (rest, date) = rest.rsplit_once(" (")?;
    let date = date.strip_suffix(')')?;
    if !is_date(date) {
        return None;
    }
    Some(Listed {
        file: file.to_string(),
        title: title.to_string(),
        summary: rest.strip_prefix(": ").unwrap_or("").to_string(),
        date: date.to_string(),
    })
}

/// The list of the pages under `dir`, written from their headers: one
/// line a page, the most recently changed first. `texts` is every page
/// as it will stand (a page taken out is not among them); `changed` are
/// the pages changing now, which take `today`; any other keeps the day
/// the list has for it.
pub fn list_text(
    kind: FileKind,
    dir: &str,
    texts: &BTreeMap<String, String>,
    old_list: Option<&str>,
    changed: &[String],
    today: &str,
) -> String {
    let read: Vec<Listed> = old_list
        .unwrap_or("")
        .lines()
        .filter_map(read_list_line)
        .collect();
    let order: Vec<String> = read.iter().map(|l| l.file.clone()).collect();
    let had: BTreeMap<String, String> = read.into_iter().map(|l| (l.file, l.date)).collect();
    let mut all: Vec<Listed> = texts
        .iter()
        .filter(|(p, _)| p.starts_with(dir) && kind_of(p) == Some(kind))
        .map(|(p, text)| {
            let page = page_of(kind, p, text);
            let file = p[dir.len()..].to_string();
            Listed {
                date: match changed.contains(p) {
                    true => today.to_string(),
                    false => had.get(&file).cloned().unwrap_or_else(|| today.to_string()),
                },
                title: cut(&page.title, TITLE_MAX),
                summary: cut(&page.summary, SUMMARY_MAX),
                file,
            }
        })
        .collect();
    // Newest first. A day has no order of its own: the pages changing
    // now lead it, and the rest keep the order the list had them in.
    let place = |l: &Listed| {
        let now = changed
            .iter()
            .any(|p| p[dir.len().min(p.len())..] == l.file);
        (
            !now,
            order
                .iter()
                .position(|f| *f == l.file)
                .unwrap_or(usize::MAX),
        )
    };
    all.sort_by(|a, b| {
        b.date
            .cmp(&a.date)
            .then(place(a).cmp(&place(b)))
            .then(a.title.cmp(&b.title))
    });
    let lines: Vec<String> = all.iter().map(list_line).collect();
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_notes_times_carry_their_offset_and_the_note_its_zone() {
        // specs/124 contracts/folder-times.md.
        let note = with_note_zone(
            "- 09:14 -05:00 Packed for Lisbon (chat)\n- 14:20 +00:00 Europe/Lisbon Landed (chat)\n",
            "America/New_York",
        );
        assert_eq!(note_zone(&note).as_deref(), Some("America/New_York"));
        // A note that already names its zone keeps it.
        assert_eq!(with_note_zone(&note, "Asia/Tokyo"), note);
        let got = entries(FileKind::Note, &note);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].text, "Packed for Lisbon");
        assert_eq!(got[1].text, "Landed");
        assert_eq!(
            split_time("09:14 -05:00 Packed"),
            (Some("09:14 -05:00"), "Packed")
        );
        assert_eq!(
            split_time("14:20 +00:00 Europe/Lisbon Landed"),
            (Some("14:20 +00:00 Europe/Lisbon"), "Landed")
        );
        assert_eq!(
            split_time("09:00 The petrel"),
            (Some("09:00"), "The petrel")
        );
        assert_eq!(minute_of("14:20 +00:00 Europe/Lisbon"), Some(860));
        assert_eq!(offset_of("09:14 -05:00"), Some(-18_000));
        assert_eq!(offset_of("09:14"), None);
        assert!(gateway_heading("## 08:00 -05:00 Your schedule: Bike"));
    }

    use super::*;

    #[test]
    fn a_days_note_is_in_its_year_and_month() {
        // specs/122 FR-025, FR-026.
        assert_eq!(
            note_path("2026-12-31"),
            "memory/daily-notes/2026/12/2026-12-31.md"
        );
        assert_eq!(
            note_path("2027-01-01"),
            "memory/daily-notes/2027/01/2027-01-01.md"
        );
        assert_eq!(
            note_day("memory/daily-notes/2027/01/2027-01-01.md"),
            Some("2027-01-01")
        );
        assert_eq!(note_day("memory/daily-notes/2027-01-01.md"), None);
        let r = reference(&note_path("2027-01-01"), "- a line");
        assert_eq!(
            about(&r, "", &serde_json::Value::Null),
            serde_json::json!({"day": "2027-01-01", "file": "daily-notes/2027/01/2027-01-01.md"})
        );
    }

    #[test]
    fn a_path_is_one_of_memorys_kinds_or_nothing() {
        assert_eq!(kind_of("memory/MEMORY.md"), Some(FileKind::Long));
        assert_eq!(kind_of("memory/people/sam.md"), Some(FileKind::Person));
        assert_eq!(kind_of("memory/people/INDEX.md"), Some(FileKind::List));
        assert_eq!(
            kind_of("memory/subjects/the-move.md"),
            Some(FileKind::Subject)
        );
        assert_eq!(
            kind_of("memory/daily-notes/2026/12/2026-12-24.md"),
            Some(FileKind::Note)
        );
        for no in [
            // specs/122 FR-027: straight under daily-notes/, or in a
            // month that isn't its date's, a file is no note.
            "memory/daily-notes/2026-12-24.md",
            "memory/daily-notes/2026/11/2026-12-24.md",
            "memory/daily-notes/2025/12/2026-12-24.md",
            "memory/daily-notes/2026/12/x/2026-12-24.md",
            "memory/other.md",
            "memory/people/x/y.md",
            "memory/people/sam.txt",
            "memory/daily-notes/today.md",
            "memory/daily-notes/INDEX.md",
            "schedules/x/schedule.md",
        ] {
            assert_eq!(kind_of(no), None, "{no}");
        }
        assert_eq!(
            path_of("people/sam.md").as_deref(),
            Some("memory/people/sam.md")
        );
        assert_eq!(path_of("memory/MEMORY.md").as_deref(), Some(LONG));
        for no in [
            "../x.md",
            "people/../../x.md",
            ".git/config",
            "people/a b.md",
            "",
        ] {
            assert_eq!(path_of(no), None, "{no}");
        }
        assert_eq!(key("memory/people/sam.md"), "people:sam.md");
        assert_eq!(
            path_of_key("people:sam.md").as_deref(),
            Some("memory/people/sam.md")
        );
        let r = reference("memory/people/sam.md", "- Likes tea (2026-12-24, chat)");
        assert_eq!(
            parse_ref(&r),
            Some((
                "memory/people/sam.md".to_string(),
                r[r.len() - 12..].to_string()
            ))
        );
        assert_eq!(parse_ref("people:sam.md:nothex"), None);
        assert_eq!(parse_ref("nowhere:abcdefabcdef"), None);
    }

    #[test]
    fn an_entry_is_a_list_line_with_the_gateways_stamp() {
        let page = "---\nname: Sam\nsummary: Plays the cello\n---\n# Notes\n- Likes tea (2026-12-24, chat)\n\
                    - Lives in Leeds (north side) (2026-12-20, you)\nplain text\n- A line by hand\n";
        let e = entries(FileKind::Person, page);
        assert_eq!(
            e.iter()
                .map(|e| (e.line, e.text.as_str(), e.from.as_str()))
                .collect::<Vec<_>>(),
            [
                (6, "Likes tea", "chat"),
                (7, "Lives in Leeds (north side)", "you"),
                (9, "A line by hand", ""),
            ]
        );
        let note = "- 09:15 The plumber will call back (chat)\n- 14:05 Bins went out (your schedule)\n\
                    ## 12:30 Your schedule: Bike repair check\n- Something changed; you were told. (sesh)\n\
                    ## Later\n- 15:00 Ordinary again (chat)\n";
        let e = entries(FileKind::Note, note);
        assert_eq!(
            e.iter()
                .map(|e| (e.text.as_str(), e.from.as_str(), e.gateways))
                .collect::<Vec<_>>(),
            [
                ("The plumber will call back", "chat", false),
                ("Bins went out", "your schedule", false),
                ("Something changed; you were told.", "sesh", true),
                ("Ordinary again", "chat", false),
            ]
        );
        assert!(entries(FileKind::List, "- [Sam](sam.md): x (2026-12-24)\n").is_empty());
        assert_eq!(
            line_for(FileKind::Person, "Likes tea", "2026-12-24", "14:05", "chat"),
            "- Likes tea (2026-12-24, chat)"
        );
        assert_eq!(
            line_for(
                FileKind::Note,
                "Likes tea",
                "2026-12-24",
                "14:05",
                "your job"
            ),
            "- 14:05 Likes tea (your job)"
        );
    }

    #[test]
    fn text_cannot_pass_itself_off_as_stamped() {
        assert_eq!(clean("  Likes   tea \n now "), "Likes tea now");
        assert_eq!(clean("Likes tea (2026-01-01, you)"), "Likes tea");
        assert_eq!(clean("Likes tea (you) (2020-01-01, operator)"), "Likes tea");
        assert_eq!(clean("Likes tea (your schedule)"), "Likes tea");
        assert_eq!(clean("Likes tea (green)"), "Likes tea (green)");
        assert_eq!(clean("- # Likes tea"), "Likes tea");
        assert_eq!(clean("(you)"), "");
    }

    #[test]
    fn a_files_text_gains_loses_and_swaps_a_line() {
        assert_eq!(with_entry(FileKind::Long, "", "- a"), "- a\n");
        assert_eq!(
            with_entry(FileKind::Long, "# H\n- a\n\n", "- b"),
            "# H\n- a\n- b\n"
        );
        let note = "- 09:00 a (chat)\n\n## 12:30 Your schedule: X\n- told (sesh)\n";
        assert_eq!(
            with_entry(FileKind::Note, note, "- 13:00 b (chat)"),
            "- 09:00 a (chat)\n- 13:00 b (chat)\n\n## 12:30 Your schedule: X\n- told (sesh)\n"
        );
        assert_eq!(
            with_entry(
                FileKind::Note,
                "## 12:30 Your schedule: X\n- told (sesh)\n",
                "- 13:00 b (chat)"
            ),
            "- 13:00 b (chat)\n\n## 12:30 Your schedule: X\n- told (sesh)\n"
        );
        assert_eq!(with_line("a\nb\nc\n", 2, "B"), "a\nB\nc\n");
        assert_eq!(without_line("a\nb\nc\n", 2), "a\nc\n");
        assert_eq!(without_line("a\n", 1), "");
    }

    #[test]
    fn a_restatement_shares_half_the_words() {
        assert!(restates(
            "Kari's birthday is 3 May",
            "Kari's birthday is on 3 May"
        ));
        assert!(!restates(
            "The ferry leaves at noon",
            "The dipstick is in the shed"
        ));
        assert_eq!(
            normalised(" Kari's  Birthday is 3 May. "),
            "kari's birthday is 3 may"
        );
        assert_eq!(
            word_count("# Home\n- Keeps Friday afternoons free (2026-12-24, chat)\n"),
            7
        );
    }

    #[test]
    fn a_page_is_found_by_its_names_and_a_list_is_written_from_the_headers() {
        let mut files = Files::new();
        let t = |text: &str| sesh_gateway_core::folders::Text {
            text: text.to_string(),
            version: String::new(),
        };
        let sam = new_page(
            FileKind::Person,
            "Sam Okafor",
            "Plays the cello",
            "- Plays the cello (2026-12-20, chat)",
        );
        assert_eq!(
            sam,
            "---\nname: Sam Okafor\nsummary: Plays the cello\n---\n- Plays the cello (2026-12-20, chat)\n"
        );
        files.insert("memory/people/sam-okafor.md".into(), t(&sam));
        files.insert(
            "memory/people/dana.md".into(),
            t("---\nname: Dana\nsummary: The plumber\nalso: D, Dana P.\n---\n- Calls back next week\n"),
        );
        files.insert("memory/people/INDEX.md".into(), t(""));
        let find = |n: &str| page_named(FileKind::Person, &files, PEOPLE, n);
        assert_eq!(
            find("sam okafor").as_deref(),
            Some("memory/people/sam-okafor.md")
        );
        assert_eq!(find("dana p.").as_deref(), Some("memory/people/dana.md"));
        assert_eq!(find("Sam"), None);
        // Another page that makes the same name gets a second file.
        assert_eq!(
            new_path(&files, PEOPLE, "Sam  Okafor!"),
            "memory/people/sam-okafor-2.md"
        );
        assert_eq!(
            new_path(&files, PEOPLE, "INDEX"),
            "memory/people/index-page.md"
        );
        assert_eq!(
            new_path(&files, PEOPLE, "../../etc/passwd"),
            "memory/people/etc-passwd.md"
        );
        let texts: BTreeMap<String, String> = files
            .iter()
            .map(|(p, t)| (p.clone(), t.text.clone()))
            .collect();
        let old = "- [Dana](dana.md): The plumber (2026-12-01)\n";
        let list = list_text(
            FileKind::Person,
            PEOPLE,
            &texts,
            Some(old),
            &["memory/people/sam-okafor.md".to_string()],
            "2026-12-24",
        );
        assert_eq!(
            list,
            "- [Sam Okafor](sam-okafor.md): Plays the cello (2026-12-24)\n\
             - [Dana](dana.md): The plumber (2026-12-01)\n"
        );
        assert_eq!(
            read_list_line(list.lines().next().unwrap()),
            Some(Listed {
                file: "sam-okafor.md".into(),
                title: "Sam Okafor".into(),
                summary: "Plays the cello".into(),
                date: "2026-12-24".into(),
            })
        );
        // A page with no header is called by its file.
        assert_eq!(
            page_of(
                FileKind::Subject,
                "memory/subjects/the-move.md",
                "- Boxes\n"
            )
            .title,
            "the-move"
        );
    }
}
