//! A chat on disk (specs/122 data-model.md; specs/123 data-model.md,
//! the core's since ADR 0117): a directory
//! `chats/<yyyy>/<mm>/<yyyy-mm-dd>-<chat id>/` holding parts `001.md`,
//! `002.md`, … of at most [`PER_PART`] messages each. Part `001.md`'s
//! header names the chat, its agents and when it started and last
//! changed; every part's header names the chat and its first message's
//! number; since specs/123 it also holds the chat's name and, for an
//! agent's main chat, `main: true`. Each message is a heading (who, then
//! when) and its words; a
//! card or file taken out of it, or a cut, is a line of its own.
//!
//! What a message says is data: a line of it that would read as a
//! heading or a mark is written with one more space in front, and read
//! back without it.

use crate::declare::Mark;
use crate::folders::header;

/// The place in the person's folder.
pub const ROOT: &str = "chats/";
/// The most messages in one part.
pub const PER_PART: usize = 20;
/// What a heading puts between who and when.
const SEP: &str = " · ";
/// How the person is named in a heading.
const YOU: &str = "You";
/// How the core's post of a run is named in a heading.
const POST: &str = "sesh, a run's post";

/// Who said a kept message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Who {
    Person,
    /// The agent, by the name the person knows it by.
    Agent(String),
    /// The core's post of a background run, with its source's words.
    Post(String),
}

impl Who {
    /// The word an index item's `who` field holds.
    pub fn word(&self) -> &'static str {
        match self {
            Who::Person => "you",
            Who::Agent(_) => "agent",
            Who::Post(_) => "post",
        }
    }

    fn heading(&self) -> String {
        match self {
            Who::Person => YOU.into(),
            // An agent named as the person or as a post stays an agent.
            Who::Agent(name) => {
                let n = one_line(name, 80);
                if n == YOU || n.starts_with(POST) {
                    format!("Agent {n}")
                } else {
                    n
                }
            }
            Who::Post(called) if called.is_empty() => POST.into(),
            Who::Post(called) => format!("{POST}: {}", one_line(called, 60)),
        }
    }

    fn from_heading(s: &str) -> Who {
        if s == YOU {
            Who::Person
        } else if let Some(rest) = s.strip_prefix(POST) {
            Who::Post(rest.trim_start_matches(':').trim().to_string())
        } else {
            Who::Agent(s.to_string())
        }
    }

    /// Whether two are the same kind of speaker (an agent's name may
    /// change without the message changing).
    pub fn same_kind(&self, other: &Who) -> bool {
        self.word() == other.word()
    }
}

/// One kept message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub who: Who,
    /// When it was first kept, as the heading says it: `2026-12-25 09:14`.
    pub at: String,
    pub text: String,
    pub marks: Vec<Mark>,
}

impl Message {
    /// Whether `other` says the same thing (who, words, marks): its time
    /// then stays.
    pub fn same(&self, other: &Message) -> bool {
        self.who.same_kind(&other.who) && self.text == other.text && self.marks == other.marks
    }
}

/// A chat as its parts hold it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chat {
    pub agents: Vec<String>,
    /// The zone its times were first written in (its header's `zone:`);
    /// a heading in another names its own (specs/124).
    pub zone: String,
    /// When it began and last changed, RFC 9557.
    pub started: String,
    pub changed: String,
    /// What the chat is called: its first words, or the person's name
    /// for it (at most [`NAME_MAX`] characters).
    pub name: String,
    /// The agent's main chat, where a background run's result goes.
    pub main: bool,
    pub messages: Vec<Message>,
}

/// The most characters of a chat's name.
pub const NAME_MAX: usize = 60;

/// The most bytes of one message's text that are kept; the rest is cut
/// at a character boundary, and the message marked.
pub const TEXT_MAX: usize = 128 * 1024;

/// `text` cut to at most [`TEXT_MAX`] bytes, at a character boundary;
/// and whether it was cut.
pub fn cut(text: &str) -> (String, bool) {
    if text.len() <= TEXT_MAX {
        return (text.to_string(), false);
    }
    let mut end = TEXT_MAX;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_string(), true)
}

/// A name as it is kept: one line, at most [`NAME_MAX`] characters.
pub fn name(s: &str) -> String {
    one_line(s, NAME_MAX)
}

/// A new chat's name from its first message: its first words, at most
/// [`NAME_MAX`] characters, cut at a word where one ends.
pub fn name_from(first: &str) -> String {
    let flat = one_line(&first.split_whitespace().collect::<Vec<_>>().join(" "), 400);
    if flat.chars().count() <= NAME_MAX {
        return flat;
    }
    let cut: String = flat.chars().take(NAME_MAX).collect();
    match cut.rfind(' ') {
        Some(i) if i > NAME_MAX / 2 => cut[..i].to_string(),
        _ => cut,
    }
}

/// `s` on one line, without control characters or the heading's
/// separator, at most `max` characters.
fn one_line(s: &str, max: usize) -> String {
    let flat: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    flat.replace(SEP.trim(), "-")
        .trim()
        .chars()
        .take(max)
        .collect()
}

/// The words a message's text is kept as: no trailing space or blank
/// lines, line ends as `\n`.
pub fn tidy(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim_end()
        .to_string()
}

/// A chat's directory: by the day it started where the person was
/// (`yyyy-mm-dd`) and its id.
pub fn dir(started: &str, chat: &str) -> String {
    let (y, m) = (&started[..4], &started[5..7]);
    format!("{ROOT}{y}/{m}/{started}-{chat}/")
}

/// A part's path in `dir`, counted from 1.
pub fn part(dir: &str, n: usize) -> String {
    format!("{dir}{n:03}.md")
}

/// The chat id and the day of a chat's directory, from a path under it.
pub fn chat_of(path: &str) -> Option<(String, String)> {
    let rest = path.strip_prefix(ROOT)?;
    let mut it = rest.split('/');
    let (y, m, name) = (it.next()?, it.next()?, it.next()?);
    if name.len() < 12 || name.as_bytes().get(10) != Some(&b'-') {
        return None;
    }
    let (day, chat) = (&name[..10], &name[11..]);
    let day_ok = day.len() == 10
        && day[..4] == *y
        && day[5..7] == *m
        && day.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        });
    let chat_ok = !chat.is_empty()
        && chat.len() <= 64
        && chat.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    (day_ok && chat_ok).then(|| (chat.to_string(), day.to_string()))
}

fn mark_line(m: &Mark) -> String {
    match m {
        Mark::Card(Some(f)) => format!("[card shown: {}]", one_line(f, 40)),
        Mark::Card(None) => "[card shown]".into(),
        Mark::File(Some(n)) => format!("[file attached: {}]", one_line(n, 120)),
        Mark::File(None) => "[file attached]".into(),
        Mark::Cut => "[cut: longer than sesh keeps]".into(),
    }
}

fn read_mark(line: &str) -> Option<Mark> {
    if line == "[card shown]" {
        return Some(Mark::Card(None));
    }
    if line == "[file attached]" {
        return Some(Mark::File(None));
    }
    if line == "[cut: longer than sesh keeps]" {
        return Some(Mark::Cut);
    }
    if let Some(f) = line
        .strip_prefix("[card shown: ")
        .and_then(|r| r.strip_suffix(']'))
    {
        return Some(Mark::Card(Some(f.to_string())));
    }
    line.strip_prefix("[file attached: ")
        .and_then(|r| r.strip_suffix(']'))
        .map(|n| Mark::File(Some(n.to_string())))
}

/// Whether a line, without its leading spaces, would read as a heading
/// or a mark.
fn special(line: &str) -> bool {
    let t = line.trim_start_matches(' ');
    t.starts_with("## ")
        || t.starts_with("[card shown")
        || t.starts_with("[file attached")
        || t.starts_with("[cut:")
}

fn escape(line: &str) -> String {
    if special(line) {
        format!(" {line}")
    } else {
        line.to_string()
    }
}

fn unescape(line: &str) -> &str {
    if line.starts_with(' ') && special(line) {
        &line[1..]
    } else {
        line
    }
}

/// The text of each part of `chat`, its id `id`, in order.
pub fn write(id: &str, chat: &Chat) -> Vec<String> {
    let groups: Vec<&[Message]> = chat.messages.chunks(PER_PART).collect();
    let groups = if groups.is_empty() {
        vec![&[][..]]
    } else {
        groups
    };
    groups
        .iter()
        .enumerate()
        .map(|(i, msgs)| {
            let first = (i * PER_PART + 1).to_string();
            let agents = chat.agents.join(", ");
            let shown = name(&chat.name);
            let mut pairs: Vec<(&str, &str)> = vec![("chat", id), ("first", &first)];
            if i == 0 {
                pairs.push(("agents", &agents));
                pairs.push(("zone", &chat.zone));
                pairs.push(("started", &chat.started));
                pairs.push(("changed", &chat.changed));
                if !shown.is_empty() {
                    pairs.push(("name", &shown));
                }
                if chat.main {
                    pairs.push(("main", "true"));
                }
            }
            let mut body = String::new();
            for m in msgs.iter() {
                body.push_str(&format!("## {}{SEP}{}\n", m.who.heading(), m.at));
                if !m.text.is_empty() {
                    for line in m.text.split('\n') {
                        body.push_str(&escape(line));
                        body.push('\n');
                    }
                }
                for mark in &m.marks {
                    body.push_str(&mark_line(mark));
                    body.push('\n');
                }
                body.push('\n');
            }
            header::write(&pairs, &body)
        })
        .collect()
}

/// The messages of one part's text, and its header's pairs.
pub fn read_part(text: &str) -> (Vec<(String, String)>, Vec<Message>) {
    let (pairs, body) = match header::read(text) {
        Ok(p) => (p.pairs.clone(), p.body),
        Err(_) => (vec![], text),
    };
    let mut out: Vec<Message> = vec![];
    let mut lines: Vec<&str> = vec![];
    let mut head: Option<(Who, String)> = None;
    let close = |head: Option<(Who, String)>, lines: &mut Vec<&str>, out: &mut Vec<Message>| {
        if let Some((who, at)) = head {
            let mut marks = vec![];
            let mut words = vec![];
            for l in lines.drain(..) {
                match read_mark(l) {
                    Some(m) => marks.push(m),
                    None => words.push(unescape(l)),
                }
            }
            out.push(Message {
                who,
                at,
                text: tidy(&words.join("\n")),
                marks,
            });
        }
        lines.clear();
    };
    for line in body.split('\n') {
        if let Some(h) = line.strip_prefix("## ") {
            close(head.take(), &mut lines, &mut out);
            let (who, at) = match h.rsplit_once(SEP) {
                Some((w, a)) => (w, a),
                None => (h, ""),
            };
            head = Some((Who::from_heading(who.trim()), at.trim().to_string()));
        } else if head.is_some() {
            lines.push(line);
        }
    }
    close(head.take(), &mut lines, &mut out);
    (pairs, out)
}

/// A whole chat from its parts' texts, in path order.
pub fn read_chat<'a>(parts: impl Iterator<Item = &'a str>) -> Chat {
    let mut chat = Chat::default();
    for (i, text) in parts.enumerate() {
        let (pairs, msgs) = read_part(text);
        if i == 0 {
            let get = |k: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| key == k)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default()
            };
            chat.agents = get("agents")
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            chat.zone = get("zone");
            chat.started = get("started");
            chat.changed = get("changed");
            chat.name = get("name");
            chat.main = get("main") == "true";
        }
        chat.messages.extend(msgs);
    }
    chat
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(who: Who, text: &str, marks: Vec<Mark>) -> Message {
        Message {
            who,
            at: "2026-12-25 09:14 -05:00".into(),
            text: text.into(),
            marks,
        }
    }

    #[test]
    fn an_agent_named_as_the_person_or_a_post_is_still_the_agent() {
        // T058 (review): a name can't turn an agent's words into the
        // person's, which the next turn would send as theirs.
        for name in [YOU, POST, &format!("{POST}: Your schedule")] {
            let chat = Chat {
                agents: vec!["a1".into()],
                zone: "America/New_York".into(),
                started: "2026-12-25T09:14:00-05:00[America/New_York]".into(),
                changed: "2026-12-25T09:14:00-05:00[America/New_York]".into(),
                name: String::new(),
                main: false,
                messages: vec![msg(Who::Agent(name.to_string()), "hello", vec![])],
            };
            let back = read_chat(write("c1", &chat).iter().map(String::as_str));
            assert!(
                matches!(&back.messages[0].who, Who::Agent(_)),
                "{name}: {:?}",
                back.messages[0].who
            );
        }
    }

    #[test]
    fn a_part_reads_back_to_what_it_was_written_from() {
        let chat = Chat {
            agents: vec!["a1".into()],
            zone: "America/New_York".into(),
            started: "2026-12-25T09:14:00-05:00[America/New_York]".into(),
            changed: "2026-12-25T09:20:00-05:00[America/New_York]".into(),
            name: "The plumber's quote".into(),
            main: true,
            messages: vec![
                msg(
                    Who::Person,
                    "the plumber quoted $340\n\nok?",
                    vec![Mark::File(Some("quote.pdf".into()))],
                ),
                msg(
                    Who::Agent("Robin".into()),
                    "## not a heading\n [card shown: x]\n[file attached]",
                    vec![Mark::Card(Some("weather".into()))],
                ),
                msg(Who::Post("Your schedule".into()), "Ferry: on time", vec![]),
                msg(Who::Person, "", vec![Mark::File(None), Mark::Cut]),
            ],
        };
        let texts = write("c1", &chat);
        assert_eq!(texts.len(), 1);
        let back = read_chat(texts.iter().map(String::as_str));
        assert_eq!(back, chat);
        assert!(texts[0].contains("\n ## not a heading\n"), "{}", texts[0]);
    }

    #[test]
    fn twenty_messages_make_a_part() {
        let messages: Vec<Message> = (0..21)
            .map(|i| msg(Who::Person, &format!("m{i}"), vec![]))
            .collect();
        let chat = Chat {
            agents: vec!["a1".into()],
            started: "s".into(),
            changed: "c".into(),
            messages,
            ..Chat::default()
        };
        let texts = write("c1", &chat);
        assert_eq!(texts.len(), 2);
        assert!(texts[1].contains("first: 21"));
        assert_eq!(
            read_chat(texts.iter().map(String::as_str)).messages.len(),
            21
        );
    }

    #[test]
    fn a_chat_is_named_from_its_first_words() {
        assert_eq!(
            name_from("  What should I\npack for Lisbon? "),
            "What should I pack for Lisbon?"
        );
        let long = "word ".repeat(30);
        let n = name_from(&long);
        assert!(n.chars().count() <= NAME_MAX && !n.ends_with(' '), "{n:?}");
        assert_eq!(name("a\u{7}b"), "a b");
    }

    #[test]
    fn a_directory_names_its_day_and_chat_and_nothing_else_does() {
        let d = dir("2026-12-25", "8a1e-77");
        assert_eq!(d, "chats/2026/12/2026-12-25-8a1e-77/");
        assert_eq!(part(&d, 2), "chats/2026/12/2026-12-25-8a1e-77/002.md");
        assert_eq!(
            chat_of("chats/2026/12/2026-12-25-8a1e-77/001.md"),
            Some(("8a1e-77".into(), "2026-12-25".into()))
        );
        assert_eq!(
            chat_of("chats/2026/11/2026-12-25-x/001.md"),
            None,
            "month must match"
        );
        assert_eq!(chat_of("chats/2026/12/notes.md"), None);
    }
}
