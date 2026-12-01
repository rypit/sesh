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

/// The page's styles for the boxes and markers.
pub const CSS: &str = "dl.fields{margin:16px 0}dl.fields dt{font-weight:600;margin-top:12px}\
dl.fields dt code{font-weight:400;opacity:.8}dl.fields dt .extra{font-weight:400;font-size:13px;opacity:.7}\
dl.fields dd{margin:4px 0 0}\
.value{border:2px solid #8a8a8a;border-radius:6px;padding:8px 10px;white-space:pre-wrap;overflow-wrap:anywhere;\
unicode-bidi:isolate;overflow:auto;max-height:60vh;background:#fafaf8;color:#111}\
.mk{background:#ffd84d;color:#000;font:12px ui-monospace,monospace;border-radius:3px;padding:0 2px}\
mark.na{background:#ffb4a8;color:#000}mark.na sup{font:10px ui-monospace,monospace}\
@media(prefers-color-scheme:dark){.value{background:#1c1c1c;color:#eee;border-color:#777}}";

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
    let mut out = String::from("<fieldset id=choices><legend>Your choices</legend>");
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
    fn choices_are_form_controls_with_the_gateways_labels_escaped() {
        use crate::approvals::fields::{Choice, ChoiceKind};
        assert_eq!(choices_html(&[]), "");
        let html = choices_html(&[
            Choice {
                key: "where".into(),
                label: "Where results go".into(),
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
                label: "May notify me during quiet hours".into(),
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
            html.contains(r#"<input type=checkbox data-choice="loud"> May notify"#),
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
