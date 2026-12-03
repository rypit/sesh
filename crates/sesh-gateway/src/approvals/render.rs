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

use super::fields::Shown;
use serde_json::Value;
use sesh_core::FieldKind;

/// The page's and the card's styles: the summary a person reads
/// (specs/032), and the boxes and markers of the details. The buttons
/// are the card's shared ones on the card (`pages::card`), and the
/// page's own on the page.
pub const CSS: &str = "dl.fields{margin:10px 0}dl.fields dt{opacity:.75;margin-top:8px}\
dl.fields dt code{font-weight:400;opacity:.8}dl.fields dt .extra{font-weight:400;font-size:13px;opacity:.7}\
dl.fields dd{margin:4px 0 0}\
.value{border-radius:6px;padding:6px 10px;white-space:pre-wrap;overflow-wrap:anywhere;\
unicode-bidi:isolate;overflow:auto;max-height:60vh;background:#f3f3f6;color:#111;font:13px ui-monospace,monospace}\
.mk{background:#ffd84d;color:#000;font:12px ui-monospace,monospace;border-radius:3px;padding:0 2px}\
mark.na{background:#ffb4a8;color:#000}mark.na sup{font:10px ui-monospace,monospace}\
.who{font-size:13px;opacity:.7;margin:0 0 2px}h1.ask{font-size:20px;margin:0 0 10px}\
dl.sum{display:grid;grid-template-columns:auto 1fr;gap:4px 12px;margin:8px 0}dl.sum dt{opacity:.7}\
dl.sum dd{margin:0;overflow-wrap:anywhere;unicode-bidi:isolate}\
.lbl{font-size:14px;opacity:.7;margin:10px 0 4px}.head{margin:0 0 6px;overflow-wrap:anywhere}\
.q{background:#f3f3f6;color:#111;border-radius:8px;padding:8px 10px;white-space:pre-wrap;overflow-wrap:anywhere;\
unicode-bidi:isolate;overflow:auto;max-height:50vh;margin:0 0 8px}\
.warn{background:#fff3d6;color:#6b4700;border-radius:8px;padding:8px 10px;margin:10px 0;font-size:14px}\
.row{display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin:12px 0 4px}\
.exp{font-size:13px;opacity:.7;margin-left:auto}\
details.more{margin-top:10px;font-size:14px}details.more>summary{opacity:.75;cursor:pointer}\
fieldset#choices{border:0;padding:0;margin:10px 0}\
@media(prefers-color-scheme:dark){.value{background:#222229;color:#eee}.q{background:#222229;color:#eee}\
.warn{background:#2c2513;color:#f0c869}}";

/// The full approval page's buttons, after `CSS`: Approve is the dark
/// one. The card has the shared card buttons instead (specs/034).
pub const PAGE_BUTTONS: &str = ".row button{min-height:40px;border-radius:9px;padding:8px 18px;margin:0;border:1px solid #9a9aa6;background:transparent;color:inherit}\
.row button.go{background:#1b1b1f;color:#fff;border-color:#1b1b1f;font-weight:600}\
@media(prefers-color-scheme:dark){.row button.go{background:#ececf1;color:#171717;border-color:#ececf1}}";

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
pub fn summary_html(connector: &str, method: &str, fields: &[Shown]) -> (String, Look) {
    let mut look = Look::default();
    let (mut rows, mut quotes) = (String::new(), String::new());
    let (head, used) = headline(connector, method, fields);
    for f in fields {
        let value = value_html(&f.value, f.kind);
        look.hidden |= value.contains("class=mk") || value.contains("class=na");
        if f.extra {
            look.unplaced |= !f.restated;
            continue;
        }
        if DETAIL_ONLY.contains(&f.label.as_str()) || used.contains(&f.label.as_str()) {
            continue;
        }
        let label = text_html(&f.label, FieldKind::Other);
        if f.kind == FieldKind::Text {
            quotes.push_str(&format!(
                "<p class=lbl>{label}</p><div class=q dir=auto>{value}</div>"
            ));
        } else {
            rows.push_str(&format!("<dt>{label}</dt><dd dir=auto>{value}</dd>"));
        }
    }
    let rows = if rows.is_empty() {
        rows
    } else {
        format!("<dl class=sum>{rows}</dl>")
    };
    (format!("{head}{rows}{quotes}"), look)
}

/// One line for an action whose labelled values read better together,
/// and the labels it used: a schedule is "<b>name</b> · every 4 hours,
/// until …". The name is the agent's text, so it is the bold part and
/// nothing else is; every value is whole and marked as in a row. If a
/// part is missing there is no line, and the rows show what there is.
fn headline(connector: &str, method: &str, fields: &[Shown]) -> (String, Vec<&'static str>) {
    if (connector, method) != ("schedule", "propose") {
        return (String::new(), vec![]);
    }
    let find = |label: &str| {
        fields
            .iter()
            .find(|f| !f.extra && f.label == label)
            .map(|f| value_html(&f.value, f.kind))
    };
    match (find("Name"), find("Runs"), find("Until")) {
        (Some(name), Some(runs), Some(until)) => (
            format!("<p class=head dir=auto><b>{name}</b> · {runs}, until {until}</p>"),
            vec!["Name", "Runs", "Until"],
        ),
        _ => (String::new(), vec![]),
    }
}

/// Characters shown as a marker wherever they appear: C0 and C1 controls
/// and DEL, bidirectional controls, and invisible or format characters.
fn hidden(c: char) -> bool {
    let u = c as u32;
    u < 0x20
        || (0x7f..=0x9f).contains(&u)
        || matches!(
            u,
            0x00AD
                | 0x034F
                | 0x061C
                | 0x115F
                | 0x1160
                | 0x180E
                | 0x200B..=0x200F
                | 0x202A..=0x202E
                | 0x2060..=0x2064
                | 0x2066..=0x206F
                | 0x3164
                | 0xFEFF
                | 0xFFA0
                | 0xFFF9..=0xFFFB
                | 0xE0000..=0xE007F
        )
}

fn marker(c: char) -> String {
    format!("<span class=mk>⟦U+{:04X}⟧</span>", c as u32)
}

fn entity(c: char) -> Option<&'static str> {
    Some(match c {
        '&' => "&amp;",
        '<' => "&lt;",
        '>' => "&gt;",
        '"' => "&quot;",
        '\'' => "&#39;",
        _ => return None,
    })
}

/// One string, escaped and marked for a field of `kind`.
pub fn text_html(s: &str, kind: FieldKind) -> String {
    let mut out = String::with_capacity(s.len() + s.len() / 8);
    let address = matches!(kind, FieldKind::Address | FieldKind::Addresses);
    for c in s.chars() {
        if let Some(e) = entity(c) {
            out.push_str(e);
        } else if (c == '\n' || c == '\t') && kind == FieldKind::Text {
            out.push(c);
        } else if hidden(c) {
            out.push_str(&marker(c));
        } else if address && !c.is_ascii() {
            out.push_str(&format!(
                "<mark class=na>{c}<sup>U+{:04X}</sup></mark>",
                c as u32
            ));
        } else {
            out.push(c);
        }
    }
    out
}

/// A field's value: a string as text, a list of strings one per line,
/// anything else as its JSON text.
pub fn value_html(v: &Value, kind: FieldKind) -> String {
    match v {
        Value::String(s) => text_html(s, kind),
        Value::Array(a) if a.iter().all(Value::is_string) => a
            .iter()
            .map(|x| text_html(x.as_str().unwrap_or(""), kind))
            .collect::<Vec<_>>()
            .join("<br>"),
        other => text_html(
            &serde_json::to_string_pretty(other).unwrap_or_default(),
            FieldKind::Text,
        ),
    }
}

/// The page's field list: the gateway's label, then the value's box.
pub fn fields_html(fields: &[Shown]) -> String {
    let mut out = String::from("<dl class=fields>");
    for f in fields {
        let label = if f.extra {
            format!(
                "<code>{}</code> <span class=extra>(another argument)</span>",
                text_html(&f.label, FieldKind::Other)
            )
        } else {
            text_html(&f.label, FieldKind::Other)
        };
        out.push_str(&format!(
            "<dt>{label}</dt><dd><div class=\"value k-{}\" dir=auto>{}</div></dd>",
            f.kind.as_str(),
            value_html(&f.value, f.kind)
        ));
    }
    out.push_str("</dl>");
    out
}

/// The choices the person makes on this request (specs/022 research
/// R10), as form controls the page's script reads by `data-choice`.
pub fn choices_html(choices: &[super::fields::Choice]) -> String {
    use super::fields::ChoiceKind;
    if choices.is_empty() {
        return String::new();
    }
    let mut out = String::from("<fieldset id=choices>");
    for c in choices {
        let key = text_html(&c.key, FieldKind::Other);
        let label = text_html(&c.label, FieldKind::Other);
        match &c.kind {
            ChoiceKind::Flag { value, suggested } => out.push_str(&format!(
                "<p><label><input type=checkbox data-choice=\"{key}\"{}> {label}</label>{}</p>",
                if *value { " checked" } else { "" },
                if *suggested {
                    " <span class=note>(the agent suggested this)</span>"
                } else {
                    ""
                }
            )),
            ChoiceKind::OneOf { options, value } => {
                out.push_str(&format!("<p>{label}<br>"));
                for (v, l) in options {
                    out.push_str(&format!(
                        "<label><input type=radio name=\"c-{key}\" data-choice=\"{key}\" value=\"{}\"{}> {}</label><br>",
                        text_html(v, FieldKind::Other),
                        if v == value { " checked" } else { "" },
                        text_html(l, FieldKind::Other)
                    ));
                }
                out.push_str("</p>");
            }
        }
    }
    out.push_str("</fieldset>");
    out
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
            html.starts_with("<dl class=sum><dt>To</dt><dd dir=auto>"),
            "{html}"
        );
        // A long text is a quotation, whole and escaped.
        assert!(html.contains("<p class=lbl>Message</p><div class=q dir=auto>"));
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
        assert!(html.starts_with("<fieldset id=choices>") && html.ends_with("</fieldset>"));
        assert!(
            html.contains(
                r#"<input type=radio name="c-where" data-choice="where" value="this"> This chat"#
            ),
            "{html}"
        );
        assert!(
            html.contains(r#"data-choice="where" value="main" checked>"#),
            "{html}"
        );
        assert!(html.contains("&lt;b&gt;anabot&lt;/b&gt;") && !html.contains("<b>anabot"));
        assert!(
            html.contains(r#"<input type=checkbox data-choice="loud"> It may notify"#),
            "{html}"
        );
        assert!(html.contains("(the agent suggested this)"));
    }

    use super::*;
    use serde_json::json;

    /// What the renderer may emit itself; anything else with `<` came
    /// from a value.
    fn strip_own_markup(h: &str) -> String {
        let mut s = h.to_string();
        for t in [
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
            let h = text_html(v, *kind);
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
        assert_eq!(text_html("a\nb\tc", FieldKind::Text), "a\nb\tc");
        let one_line = text_html("a\nb", FieldKind::Other);
        assert!(!one_line.contains('\n') && one_line.contains("⟦U+000A⟧"));
        assert!(text_html("a\rb", FieldKind::Text).contains("⟦U+000D⟧"));
    }

    #[test]
    fn addresses_flag_every_non_ascii_character() {
        let h = text_html("p\u{0430}ypal@example.org", FieldKind::Address);
        assert!(
            h.contains("<mark class=na>\u{0430}<sup>U+0430</sup></mark>"),
            "{h}"
        );
        assert_eq!(
            text_html("café", FieldKind::Text),
            "café",
            "free text isn't flagged"
        );
    }

    #[test]
    fn a_long_body_is_shown_whole() {
        let body = "word ".repeat(2_000);
        assert_eq!(
            text_html(&body, FieldKind::Text),
            body,
            "FR-003: nothing cut"
        );
    }

    #[test]
    fn lists_go_one_per_line_and_other_values_as_text() {
        let h = value_html(&json!(["a@x.org", "<b@x.org>"]), FieldKind::Addresses);
        assert_eq!(h, "a@x.org<br>&lt;b@x.org&gt;");
        let h = value_html(&json!({"k": "<v>"}), FieldKind::Other);
        assert!(h.contains("&lt;v&gt;") && !strip_own_markup(&h).contains('<'));
        assert_eq!(value_html(&json!(7), FieldKind::Other), "7");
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
        assert!(h.starts_with("<dl class=fields><dt>To</dt>"), "{h}");
        assert!(
            h.contains("<code>To&lt;/dt&gt;&lt;dt&gt;Body</code> <span class=extra>(another argument)</span>"),
            "an extra argument's name is escaped and marked: {h}"
        );
        assert!(h.contains("class=\"value k-addresses\" dir=auto"));
        assert_eq!(h.matches("<dt>").count(), 2);
    }
}
