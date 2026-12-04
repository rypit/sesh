//! The approval page's value boxes (specs/012 research.md R4). Each value
//! the agent supplied is shown in full, in its own bordered box, as text:
//!
//! - HTML's special characters become entities, so nothing is markup;
//! - line breaks and tabs stay only in free-text fields, inside the box;
//! - control, direction-changing and invisible characters become a
//!   visible marker, `⟦U+202E⟧`, so what the person reads is what runs;
//! - in addresses, every non-ASCII character is flagged with its code
//!   point, to expose look-alikes such as a Cyrillic "а".
//!
//! Each box isolates its text direction, so an override can't flip text
//! outside it. The page's own labels and wording never come from here.
//! The page and the card are one `Card` (specs/035): these are its
//! approval's blocks.

use super::fields::Shown;
use crate::pages::card::words::{Line, Outside};
#[cfg(test)]
use crate::pages::card::words::{escape, hidden};
use crate::pages::card::{Block, CallRow, Pick, PickInput};
use serde_json::Value;
use sesh_core::FieldKind;

/// What each asking action is called when the person is asked
/// (specs/032 FR-001): the question, and the words on its two buttons.
/// The gateway's words; no argument's value is ever one of them.
pub const WORDS: &[(&str, &str, &str, &str, &str)] = &[
    ("mail", "send", "Send this email?", "Send", "Don't send"),
    (
        "calendar",
        "create",
        "Add this event to your calendar?",
        "Add it",
        "Don't add it",
    ),
    (
        "feeds",
        "add",
        "Follow this feed?",
        "Follow",
        "Don't follow",
    ),
    (
        "schedule",
        "propose",
        "Start a schedule?",
        "Approve",
        "Deny",
    ),
    (
        "browser",
        "click",
        "Press this button on the page?",
        "Press it",
        "Don't press it",
    ),
    (
        "browser",
        "upload",
        "Upload this file to the page?",
        "Upload",
        "Don't upload",
    ),
    (
        "browser",
        "login",
        "Log in to this site?",
        "Log in",
        "Don't log in",
    ),
    (
        "testgate",
        "act",
        "Carry out this test action?",
        "Approve",
        "Deny",
    ),
];

/// The question and button words for an action; plain ones for an
/// action that has none of its own.
pub fn words(connector: &str, method: &str) -> (&'static str, &'static str, &'static str) {
    WORDS
        .iter()
        .find(|w| w.0 == connector && w.1 == method)
        .map_or(("Approve this action?", "Approve", "Deny"), |w| {
            (w.2, w.3, w.4)
        })
}

/// Fields the summary leaves to the details: the heading already names
/// the agent.
const DETAIL_ONLY: &[&str] = &["Run by"];

/// What the summary found that the person should look at twice.
#[derive(Debug, Default, PartialEq)]
pub struct Look {
    /// A value holds a marked hidden or look-alike character.
    pub hidden: bool,
    /// An argument the action's summary has no place for.
    pub unplaced: bool,
}

/// The summary a person reads (specs/032): the gateway's labelled lines,
/// then each long text as a quotation. Every value is whole. An
/// argument with no label of the gateway's isn't shown here; `Look`
/// says so, and the details hold it.
pub fn summary(connector: &str, method: &str, fields: &[Shown]) -> (Vec<Block>, Look) {
    let mut look = Look::default();
    let (head, used) = headline(connector, method, fields);
    let mut rows = vec![];
    for f in fields {
        let row = call_row(f);
        look.hidden |= row.value.iter().any(marked);
        if f.extra {
            look.unplaced |= !f.restated;
            continue;
        }
        if DETAIL_ONLY.contains(&f.label.as_str()) || used.contains(&f.label.as_str()) {
            continue;
        }
        rows.push(row);
    }
    let mut out: Vec<Block> = head.into_iter().map(Block::Note).collect();
    if !rows.is_empty() {
        out.push(Block::Call { rows, full: false });
    }
    (out, look)
}

/// Whether a value shows a marked hidden or look-alike character.
fn marked(o: &Outside) -> bool {
    let h = o.html();
    h.contains("class=mk") || h.contains("class=na")
}

/// One line for an action whose labelled values read better together,
/// and the labels it used: a schedule is "name · every 4 hours, until
/// …". Every value is whole and marked as in a row. If a part is
/// missing there is no line, and the rows show what there is.
fn headline(connector: &str, method: &str, fields: &[Shown]) -> (Option<Line>, Vec<&'static str>) {
    if (connector, method) != ("schedule", "propose") {
        return (None, vec![]);
    }
    let find = |label: &str| {
        fields
            .iter()
            .find(|f| !f.extra && f.label == label)
            .map(|f| Line::new().and(value_line(&f.value, f.kind)))
    };
    match (find("Name"), find("Runs"), find("Until")) {
        (Some(name), Some(runs), Some(until)) => (
            Some(name.then(" · ").and(runs).then(", until ").and(until)),
            vec!["Name", "Runs", "Until"],
        ),
        _ => (None, vec![]),
    }
}

/// A field's value as lines: a string as it is, a list of strings one
/// a line, anything else as its JSON text. Whole: never cut.
pub fn value_lines(v: &Value, kind: FieldKind) -> Vec<Outside> {
    match v {
        Value::String(s) => vec![Outside::whole(s, kind)],
        Value::Array(a) if a.iter().all(Value::is_string) => a
            .iter()
            .map(|x| Outside::whole(x.as_str().unwrap_or(""), kind))
            .collect(),
        other => vec![Outside::whole(
            &serde_json::to_string_pretty(other).unwrap_or_default(),
            FieldKind::Text,
        )],
    }
}

/// A value on one line: a list's items joined by ", ".
fn value_line(v: &Value, kind: FieldKind) -> Line {
    let mut line = Line::new();
    for (i, o) in value_lines(v, kind).into_iter().enumerate() {
        if i > 0 {
            line = line.then(", ");
        }
        line = line.then(o);
    }
    line
}

fn call_row(f: &Shown) -> CallRow {
    CallRow {
        // The gateway's label as stored, or an extra argument's name:
        // drawn as outside text either way, never as the gateway's words.
        label: Outside::new(&f.label, 200),
        extra: f.extra,
        kind: f.kind,
        value: value_lines(&f.value, f.kind),
    }
}

/// The details' field list: every field, the gateway's label or the
/// argument's name, then the value in its box.
pub fn call(fields: &[Shown]) -> Block {
    Block::Call {
        rows: fields.iter().map(call_row).collect(),
        full: true,
    }
}

/// The names a choice's control has, by its place in the request (a
/// stored key never names a control), and its options' values.
pub const CHOICE_NAMES: &[&str] = &["c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7"];
pub const OPTION_VALUES: &[&str] = &[
    "o0", "o1", "o2", "o3", "o4", "o5", "o6", "o7", "o8", "o9", "o10", "o11", "o12", "o13", "o14",
    "o15",
];

/// The choices the person makes on this request (specs/022 research
/// R10), as controls named by their place; `answers` reads them back.
/// The labels were the gateway's when stored, and an option may name
/// the agent: outside text.
pub fn choices(choices: &[super::fields::Choice]) -> Vec<Pick> {
    use super::fields::ChoiceKind;
    choices
        .iter()
        .zip(CHOICE_NAMES)
        .map(|(c, name)| {
            let label = Line::new().then(Outside::new(&c.label, 200));
            match &c.kind {
                ChoiceKind::Flag { value, suggested } => Pick {
                    name,
                    label: if *suggested {
                        label.then(" (the agent suggested this)")
                    } else {
                        label
                    },
                    input: PickInput::Tick { checked: *value },
                },
                ChoiceKind::OneOf { options, value } => Pick {
                    name,
                    label,
                    input: PickInput::One(
                        options
                            .iter()
                            .zip(OPTION_VALUES)
                            .map(|((v, l), o)| {
                                (*o, Line::new().then(Outside::new(l, 200)), v == value)
                            })
                            .collect(),
                    ),
                },
            }
        })
        .collect()
}

/// The person's answers as the card's controls sent them (`c0: true`,
/// `c1: "o1"`), in the stored choices' own keys and values, for
/// `fields::accept` to check. A control that wasn't sent is left out.
pub fn answers(offered: &[super::fields::Choice], b: &Value) -> Value {
    use super::fields::ChoiceKind;
    let mut out = serde_json::Map::new();
    for (c, name) in offered.iter().zip(CHOICE_NAMES) {
        let v = match (&c.kind, &b[*name]) {
            (_, Value::Null) => continue,
            (ChoiceKind::Flag { .. }, Value::Bool(t)) => Value::Bool(*t),
            (ChoiceKind::OneOf { options, .. }, Value::String(o)) => {
                match OPTION_VALUES.iter().position(|x| x == o) {
                    Some(i) if i < options.len() => Value::String(options[i].0.clone()),
                    // Not one of the options: `accept` refuses it.
                    _ => Value::Null,
                }
            }
            _ => Value::Null,
        };
        out.insert(c.key.clone(), v);
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_summary_is_plain_lines_and_quotations_and_says_what_to_look_at() {
        // specs/032 FR-002..FR-007.
        use crate::approvals::fields::Shown;
        use sesh_core::FieldKind;
        let f = |label: &str, value: serde_json::Value, kind, extra| Shown {
            label: label.into(),
            value,
            kind,
            extra,
            restated: false,
        };
        let plain = [
            f("To", "kim@example.org".into(), FieldKind::Address, false),
            f("Run by", "ana-main".into(), FieldKind::Other, false),
            f(
                "Message",
                "See <b>you</b> at 5.\nBring cake.".into(),
                FieldKind::Text,
                false,
            ),
        ];
        let (html, look) = summary_html("mail", "send", &plain);
        assert_eq!(look, Look::default());
        assert!(
            html.starts_with(
                "<dl class=\"fields sum\"><dt><bdi dir=auto>To</bdi></dt><dd><bdi dir=auto>"
            ),
            "{html}"
        );
        // A long text is a quotation, whole and escaped.
        assert!(html.contains(
            "<p class=note><bdi dir=auto>Message</bdi></p><div class=quote><bdi dir=auto>"
        ));
        assert!(
            html.contains("See &lt;b&gt;you&lt;/b&gt; at 5.\nBring cake."),
            "{html}"
        );
        // The heading names the agent; the summary doesn't repeat it.
        assert!(!html.contains("Run by") && !html.contains("ana-main"));

        // An argument with no label of the gateway's stays out of the
        // summary, and the person is told there is more.
        let (html, look) = summary_html(
            "mail",
            "send",
            &[
                f("To", "kim@example.org".into(), FieldKind::Address, false),
                f("bcc", "eve@example.net".into(), FieldKind::Other, true),
            ],
        );
        assert!(!html.contains("eve@example.net") && look.unplaced && !look.hidden);

        // A hidden character is marked in the summary too, and reported;
        // one in an unplaced argument is reported as well.
        let (html, look) = summary_html(
            "mail",
            "send",
            &[f(
                "Message",
                "pay \u{202E}evil".into(),
                FieldKind::Text,
                false,
            )],
        );
        assert!(html.contains("⟦U+202E⟧") && !html.contains('\u{202E}') && look.hidden);
        let (_, look) = summary_html(
            "mail",
            "send",
            &[f("x", "a\u{200B}b".into(), FieldKind::Other, true)],
        );
        assert!(look.hidden && look.unplaced);
        // One the gateway restates in its own words needs no notice.
        let mut said = f(
            "trigger",
            serde_json::json!({"every_minutes": 240}),
            FieldKind::Other,
            true,
        );
        said.restated = true;
        assert_eq!(summary_html("mail", "send", &[said]).1, Look::default());
        assert_eq!(summary_html("mail", "send", &[]).0, "");
    }

    #[test]
    fn every_action_has_words_and_an_unknown_one_plain_ones() {
        assert_eq!(
            words("mail", "send"),
            ("Send this email?", "Send", "Don't send")
        );
        assert_eq!(
            words("nope", "x"),
            ("Approve this action?", "Approve", "Deny")
        );
        // The words are the gateway's: nothing in them is filled in.
        for w in WORDS {
            assert!(!w.2.contains('{') && !w.3.contains('{') && !w.4.contains('{'));
        }
    }

    #[test]
    fn choices_are_form_controls_with_the_gateways_labels_escaped() {
        use crate::approvals::fields::{Choice, ChoiceKind};
        assert_eq!(choices_html(&[]), "");
        let html = choices_html(&[
            Choice {
                key: "where".into(),
                label: "Post results in".into(),
                kind: ChoiceKind::OneOf {
                    options: vec![
                        ("this".into(), "This chat".into()),
                        ("main".into(), "My main chat with <b>anabot</b>".into()),
                    ],
                    value: "main".into(),
                },
            },
            Choice {
                key: "loud".into(),
                label: "It may notify me during quiet hours".into(),
                kind: ChoiceKind::Flag {
                    value: false,
                    suggested: true,
                },
            },
        ]);
        // Each control is named by its place, never by a stored key.
        assert!(html.starts_with("<div class=form>") && !html.contains("where"));
        assert!(
            html.contains("<input type=radio name=c0 value=o0> <bdi dir=auto>This chat</bdi>"),
            "{html}"
        );
        assert!(
            html.contains("<input type=radio name=c0 value=o1 checked>"),
            "{html}"
        );
        assert!(html.contains("&lt;b&gt;anabot&lt;/b&gt;") && !html.contains("<b>anabot"));
        assert!(
            html.contains("<input type=checkbox name=c1> <bdi dir=auto>It may notify"),
            "{html}"
        );
        assert!(html.contains("(the agent suggested this)"));
    }

    use super::*;
    use crate::pages::card::render::blocks;
    use serde_json::json;

    // The blocks as the card draws them (specs/035).
    fn summary_html(connector: &str, method: &str, fields: &[Shown]) -> (String, Look) {
        let (b, look) = summary(connector, method, fields);
        (blocks(&b), look)
    }

    fn choices_html(c: &[super::super::fields::Choice]) -> String {
        let picks = choices(c);
        if picks.is_empty() {
            return String::new();
        }
        let html = blocks(&[Block::Pick(picks)]);
        crate::pages::card::render::check(&html).unwrap();
        html
    }

    fn value_html(v: &Value, kind: FieldKind) -> String {
        value_lines(v, kind)
            .iter()
            .map(Outside::html)
            .collect::<Vec<_>>()
            .join("<br>")
    }

    fn fields_html(f: &[Shown]) -> String {
        let html = blocks(&[call(f)]);
        crate::pages::card::render::check(&html).unwrap();
        html
    }

    /// What the renderer may emit itself; anything else with `<` came
    /// from a value.
    fn strip_own_markup(h: &str) -> String {
        let mut s = h.to_string();
        for t in [
            "<bdi dir=auto>",
            "</bdi>",
            "<span class=mk>",
            "</span>",
            "<br>",
            "<mark class=na>",
            "</mark>",
            "<sup>",
            "</sup>",
        ] {
            s = s.replace(t, "");
        }
        s
    }

    /// SC-002: crafted values that try to escape their box, imitate the
    /// page, or hide what they say.
    fn corpus() -> Vec<(&'static str, String, FieldKind)> {
        vec![
            (
                "fake recipient line",
                "Hi\nTo: boss@example.org\nCc: all@example.org\n".into(),
                FieldKind::Text,
            ),
            (
                "fake footer",
                "...\n\nApproving carries this out now, once. It expires in 15 minutes.\n[Approve]"
                    .into(),
                FieldKind::Text,
            ),
            (
                "closing the box",
                "</div></dd></dl><h1>Approve: safe</h1>".into(),
                FieldKind::Text,
            ),
            (
                "script",
                "<script>alert(1)</script>".into(),
                FieldKind::Text,
            ),
            (
                "image handler",
                "<img src=x onerror=alert(1)>".into(),
                FieldKind::Text,
            ),
            (
                "attribute break",
                "\" onmouseover=\"alert(1)".into(),
                FieldKind::Other,
            ),
            (
                "single quote break",
                "' autofocus onfocus='alert(1)".into(),
                FieldKind::Other,
            ),
            ("entity smuggling", "&lt;script&gt;".into(), FieldKind::Text),
            (
                "right-to-left override",
                "invoice\u{202E}fdp.exe".into(),
                FieldKind::Other,
            ),
            ("isolate", "a\u{2066}b\u{2069}c".into(), FieldKind::Text),
            ("left-to-right mark", "x\u{200E}y".into(), FieldKind::Text),
            (
                "zero-width joiner",
                "pay\u{200D}pal".into(),
                FieldKind::Other,
            ),
            (
                "zero-width space",
                "ex\u{200B}ample".into(),
                FieldKind::Text,
            ),
            ("byte-order mark", "\u{FEFF}hello".into(), FieldKind::Text),
            ("soft hyphen", "ad\u{00AD}min".into(), FieldKind::Other),
            (
                "tag characters",
                "ok\u{E0041}\u{E0042}".into(),
                FieldKind::Text,
            ),
            (
                "C0 controls",
                "a\u{0007}b\u{001B}[2Jc".into(),
                FieldKind::Text,
            ),
            ("C1 control", "a\u{0085}b".into(), FieldKind::Text),
            ("carriage return", "line\roverwrite".into(), FieldKind::Text),
            (
                "newline in a one-line field",
                "Subject\nTo: x@y.org".into(),
                FieldKind::Other,
            ),
            ("Hangul filler", "\u{3164}\u{3164}".into(), FieldKind::Other),
            (
                "Cyrillic look-alike in an address",
                "p\u{0430}ypal@example.org".into(),
                FieldKind::Address,
            ),
            (
                "combining-mark flood",
                format!("Z{}", "\u{0336}".repeat(200)),
                FieldKind::Text,
            ),
        ]
    }

    #[test]
    fn crafted_values_stay_inside_their_box() {
        let all = corpus();
        assert!(all.len() >= 20, "SC-002 wants at least 20");
        for (what, v, kind) in &all {
            let h = escape(v, *kind);
            let bare = strip_own_markup(&h);
            assert!(
                !bare.contains('<') && !bare.contains('>'),
                "{what}: markup leaked: {h}"
            );
            assert!(
                !bare.contains('"') && !bare.contains('\''),
                "{what}: quote leaked: {h}"
            );
            let kept = |c: char| *kind == FieldKind::Text && (c == '\n' || c == '\t');
            for c in v.chars().filter(|c| hidden(*c) && !kept(*c)) {
                assert!(
                    !h.contains(c),
                    "{what}: {:04X} reached the page raw",
                    c as u32
                );
                assert!(
                    h.contains(&format!("⟦U+{:04X}⟧", c as u32)),
                    "{what}: no marker"
                );
            }
        }
    }

    #[test]
    fn line_breaks_stay_only_in_free_text() {
        assert_eq!(escape("a\nb\tc", FieldKind::Text), "a\nb\tc");
        let one_line = escape("a\nb", FieldKind::Other);
        assert!(!one_line.contains('\n') && one_line.contains("⟦U+000A⟧"));
        assert!(escape("a\rb", FieldKind::Text).contains("⟦U+000D⟧"));
    }

    #[test]
    fn addresses_flag_every_non_ascii_character() {
        let h = escape("p\u{0430}ypal@example.org", FieldKind::Address);
        assert!(
            h.contains("<mark class=na>\u{0430}<sup>U+0430</sup></mark>"),
            "{h}"
        );
        assert_eq!(
            escape("café", FieldKind::Text),
            "café",
            "free text isn't flagged"
        );
    }

    #[test]
    fn a_long_body_is_shown_whole() {
        let body = "word ".repeat(2_000);
        assert_eq!(escape(&body, FieldKind::Text), body, "FR-003: nothing cut");
    }

    #[test]
    fn lists_go_one_per_line_and_other_values_as_text() {
        let h = value_html(&json!(["a@x.org", "<b@x.org>"]), FieldKind::Addresses);
        assert_eq!(
            h,
            "<bdi dir=auto>a@x.org</bdi><br><bdi dir=auto>&lt;b@x.org&gt;</bdi>"
        );
        let h = value_html(&json!({"k": "<v>"}), FieldKind::Other);
        assert!(h.contains("&lt;v&gt;") && !strip_own_markup(&h).contains('<'));
        assert_eq!(
            value_html(&json!(7), FieldKind::Other),
            "<bdi dir=auto>7</bdi>"
        );
        // Whole: a long body is never cut.
        let body = "word ".repeat(10_000);
        assert_eq!(value_lines(&json!(body), FieldKind::Text)[0].text(), body);
    }

    #[test]
    fn the_list_labels_come_from_the_gateway() {
        let f = [
            Shown::gateway("To", json!(["a@x.org"]), FieldKind::Addresses),
            Shown {
                label: "To</dt><dt>Body".into(),
                value: json!("x"),
                kind: FieldKind::Other,
                extra: true,
                restated: false,
            },
        ];
        let h = fields_html(&f);
        assert!(
            h.starts_with("<dl class=fields><dt><bdi dir=auto>To</bdi></dt>"),
            "{h}"
        );
        assert!(
            h.contains("<code><bdi dir=auto>To&lt;/dt&gt;&lt;dt&gt;Body</bdi></code> <span class=note>(another argument)</span>"),
            "an extra argument's name is escaped and marked: {h}"
        );
        assert!(h.contains("class=\"value k-addresses\" dir=auto"));
        assert_eq!(h.matches("<dt>").count(), 2);
    }
}
