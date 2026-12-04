//! A `Card` drawn as HTML (specs/035 research.md R1): one function a
//! block, every text through `words`' one escape. What comes out is the
//! whole `#card`, the shell's and every `/state` answer's alike, which
//! the card script puts in place and wires by its data attributes
//! (contracts/card-page.md). Nothing here writes a link, a script, an
//! event attribute or a style attribute, and no outside text reaches an
//! attribute.

use super::model::*;
use super::words::{Outside, Slot, Time, TimeStyle, Words, escape_value};
use sesh_core::FieldKind;

/// The whole card: `#card`, its label, its blocks and the line that
/// says what happened (`#result`).
pub fn card(c: &Card) -> String {
    let poll = c
        .poll
        .map(|s| format!(" data-poll={s}"))
        .unwrap_or_default();
    let touch = if c.touch { " class=touch" } else { "" };
    format!(
        "<div id=card{touch}{poll}><p class=who>{}{}</p>{}<p id=result role=status></p></div>",
        c.icon.html(),
        c.label.html(),
        blocks(&c.blocks)
    )
}

pub(crate) fn blocks(bs: &[Block]) -> String {
    bs.iter().map(block).collect()
}

fn block(b: &Block) -> String {
    match b {
        Block::Heading(l) => format!("<h1>{}</h1>", l.html()),
        Block::Subheading(w) => format!("<h2>{}</h2>", w.html()),
        Block::Note(l) => format!("<p class=note>{}</p>", l.html()),
        Block::Warn(w) => format!(
            "<p class=warn>{}{}</p>",
            super::icon::Icon::Warning.html(),
            w.html()
        ),
        Block::Quote(o) => format!("<div class=quote>{}</div>", o.html()),
        Block::Fields(fs) => {
            let mut out = String::from("<dl class=fields>");
            for (label, v) in fs {
                let v = match v {
                    Value::Outside(o) => format!("<div class=value>{}</div>", o.html()),
                    Value::Words(w) => w.html(),
                    Value::Time(t) => t.html(),
                };
                out.push_str(&format!("<dt>{}</dt><dd>{v}</dd>", label.html()));
            }
            out.push_str("</dl>");
            out
        }
        Block::List { rows, more } => {
            let mut out = String::from("<div class=list>");
            for r in rows {
                out.push_str(&row(r));
            }
            out.push_str("</div>");
            if *more > 0 {
                out.push_str(&format!(
                    "<p class=more>{}</p>",
                    Words::fill("And {} more", vec![Slot::Num(i64::from(*more))]).html()
                ));
            }
            out
        }
        Block::Steps(ls) => format!(
            "<ol class=steps>{}</ol>",
            ls.iter()
                .map(|l| format!("<li>{}</li>", l.html()))
                .collect::<String>()
        ),
        Block::Details {
            key,
            summary,
            open,
            blocks: inner,
        } => format!(
            "<details data-k={}{}><summary>{}</summary>{}</details>",
            escape_value(key),
            if *open { " open" } else { "" },
            summary.html(),
            blocks(inner)
        ),
        Block::Form(fs) => format!(
            "<div class=form>{}</div>",
            fs.iter().map(field).collect::<String>()
        ),
        Block::Group {
            id,
            blocks: inner,
            edit,
        } => {
            let id = id
                .as_ref()
                .map(|i| format!(" data-id={}", escape_value(i.as_str())))
                .unwrap_or_default();
            if edit.is_empty() {
                format!("<div class=group{id}>{}</div>", blocks(inner))
            } else {
                format!(
                    "<div class=group{id}><div class=view>{}</div><div class=edit hidden>{}</div></div>",
                    blocks(inner),
                    blocks(edit)
                )
            }
        }
        Block::Buttons { actions, expires } => {
            let exp = expires
                .map(|t| {
                    format!(
                        "<span class=exp>{}</span>",
                        Words::fill("Expires {}", vec![Slot::Time(t)]).html()
                    )
                })
                .unwrap_or_default();
            format!(
                "<div class=row>{}{exp}</div>",
                actions.iter().map(action).collect::<String>()
            )
        }
        Block::Code(w) => format!("<pre class=code><code>{}</code></pre>", w.html()),
        Block::Time(t) => format!("<p class=note>{}</p>", t.html()),
        Block::Day(t) => format!(
            "<h2 class=day>{}</h2>",
            Time::new(t.at, TimeStyle::Day).html()
        ),
        Block::Live => "<div class=live><img id=live alt=\"\"></div>".into(),
        Block::Call { rows, full: false } => {
            // The summary: short values in rows, long texts quoted after.
            let (mut dl, mut quotes) = (String::new(), String::new());
            for r in rows {
                if r.kind == FieldKind::Text {
                    quotes.push_str(&format!(
                        "<p class=note>{}</p><div class=quote>{}</div>",
                        r.label.html(),
                        lines(&r.value)
                    ));
                } else {
                    dl.push_str(&format!(
                        "<dt>{}</dt><dd>{}</dd>",
                        r.label.html(),
                        lines(&r.value)
                    ));
                }
            }
            if dl.is_empty() {
                quotes
            } else {
                format!("<dl class=\"fields sum\">{dl}</dl>{quotes}")
            }
        }
        Block::Call { rows, full: true } => {
            let mut out = String::from("<dl class=fields>");
            for r in rows {
                let label = if r.extra {
                    format!(
                        "<code>{}</code> <span class=note>{}</span>",
                        r.label.html(),
                        Words::new("(another argument)").html()
                    )
                } else {
                    r.label.html()
                };
                out.push_str(&format!(
                    "<dt>{label}</dt><dd><div class=\"value k-{}\" dir=auto>{}</div></dd>",
                    r.kind.as_str(),
                    lines(&r.value)
                ));
            }
            out.push_str("</dl>");
            out
        }
        Block::Pick(ps) => format!(
            "<div class=form>{}</div>",
            ps.iter().map(pick).collect::<String>()
        ),
    }
}

/// A value's lines, each outside text.
fn lines(v: &[Outside]) -> String {
    v.iter().map(Outside::html).collect::<Vec<_>>().join("<br>")
}

fn pick(p: &Pick) -> String {
    let name = escape_value(p.name);
    match &p.input {
        PickInput::Tick { checked } => format!(
            "<label class=check><input type=checkbox name={name}{}> {}</label>",
            if *checked { " checked" } else { "" },
            p.label.html()
        ),
        PickInput::One(options) => {
            let mut out = format!("<p>{}</p>", p.label.html());
            for (value, label, checked) in options {
                out.push_str(&format!(
                    "<label class=check><input type=radio name={name} value={}{}> {}</label>",
                    escape_value(value),
                    if *checked { " checked" } else { "" },
                    label.html()
                ));
            }
            out
        }
    }
}

fn row(r: &Row) -> String {
    let id =
        r.id.as_ref()
            .map(|i| format!(" data-id={}", escape_value(i.as_str())))
            .unwrap_or_default();
    let sub = r
        .sub
        .as_ref()
        .map(|s| format!("<small>{}</small>", s.html()))
        .unwrap_or_default();
    let acts = if r.actions.is_empty() {
        String::new()
    } else {
        format!(
            "<div class=acts>{}</div>",
            r.actions.iter().map(action).collect::<String>()
        )
    };
    format!(
        "<div class=item{id}><div class=main><b>{}</b>{sub}</div>{acts}</div>",
        r.title.html()
    )
}

fn field(f: &Field) -> String {
    let id = escape_value(f.id);
    let label = f.label.html();
    match &f.input {
        Input::Text { value, max } => format!(
            "<label class=field><span>{label}</span><input type=text id={id} name={id} \
maxlength={max} autocomplete=off{}></label>",
            // No value is no attribute: an empty field carries nothing.
            value
                .as_ref()
                .map(|v| format!(" value=\"{}\"", escape_value(v.text())))
                .unwrap_or_default()
        ),
        Input::Password { max } => format!(
            "<label class=field><span>{label}</span><input type=password id={id} name={id} \
maxlength={max} autocomplete=off></label>"
        ),
        Input::Time { value } => format!(
            "<label class=field><span>{label}</span><input type=time id={id} name={id} \
value=\"{}\"></label>",
            value
                .map(|(h, m)| format!("{:02}:{:02}", h.min(23), m.min(59)))
                .unwrap_or_default()
        ),
        Input::Number { value, min, max } => format!(
            "<label class=field><span>{label}</span><input type=number id={id} name={id} \
min={min} max={max} value={}></label>",
            (*value).clamp(*min, *max)
        ),
        Input::Checkbox { checked } => format!(
            "<label class=check><input type=checkbox id={id} name={id}{}> {label}</label>",
            if *checked { " checked" } else { "" }
        ),
        Input::Radio { group, checked } => format!(
            "<label class=check><input type=radio id={id} name={} value={id}{}> {label}</label>",
            escape_value(group),
            if *checked { " checked" } else { "" }
        ),
        Input::TextArea { value, max } => format!(
            "<label class=field><span>{label}</span><textarea id={id} name={id} \
maxlength={max}>{}</textarea></label>",
            value
                .as_ref()
                .map(|v| escape_value(v.text()))
                .unwrap_or_default()
        ),
    }
}

fn action(a: &Action) -> String {
    let mut attrs = format!("type=button data-act={}", escape_value(a.verb));
    let path = match &a.target {
        Target::Post { path, collect } => {
            if !collect.is_empty() {
                attrs.push_str(&format!(
                    " data-collect=\"{}\"",
                    escape_value(&collect.join(" "))
                ));
            }
            path
        }
        Target::Replace { path, kind } => {
            attrs.push_str(&format!(" data-replace={}", escape_value(kind.prefix())));
            path
        }
        Target::Toggle => {
            attrs.push_str(" data-toggle");
            &""
        }
    };
    if !path.is_empty() {
        attrs.push_str(&format!(" data-path={}", escape_value(path)));
    }
    match &a.style {
        Style::Main => {}
        Style::Alt => attrs.push_str(" class=alt"),
        Style::Small => attrs.push_str(" class=sm"),
        Style::Danger { ask, go, keep } => attrs.push_str(&format!(
            " class=danger data-danger data-ask=\"{}\" data-go=\"{}\" data-keep=\"{}\"",
            ask.attr(),
            go.attr(),
            keep.attr()
        )),
    }
    format!("<button {attrs}>{}</button>", a.label.html())
}

/// The frame check's test of one drawn card (specs/035 FR-022): no
/// link, no script, no event or style attribute, no tag but those this
/// module writes, no attribute it doesn't, and no hidden character left
/// raw. `Err` says what was found.
#[cfg(test)]
pub(crate) fn check(html: &str) -> Result<(), String> {
    const TAGS: &[&str] = &[
        "div", "p", "h1", "h2", "b", "small", "span", "bdi", "details", "summary", "dl", "dt",
        "dd", "ol", "li", "label", "input", "textarea", "button", "pre", "code", "time", "img",
        "mark", "sup", "br",
    ];
    const ATTRS: &[&str] = &[
        "id",
        "class",
        "dir",
        "open",
        "type",
        "name",
        "value",
        "maxlength",
        "min",
        "max",
        "checked",
        "autocomplete",
        "datetime",
        "role",
        "alt",
        "hidden",
        "aria-hidden",
    ];
    let lower = html.to_ascii_lowercase();
    for bad in ["<a ", "<a>", "<script", "javascript:"] {
        if let Some(i) = lower.find(bad) {
            // `javascript:` is harmless as escaped text, never in a tag.
            if bad != "javascript:" || inside_tag(&lower, i) {
                return Err(format!("{bad} at {i}"));
            }
        }
    }
    if let Some(c) = html
        .chars()
        .find(|c| super::words::hidden(*c) && *c != '\n' && *c != '\t')
    {
        return Err(format!("a raw U+{:04X}", c as u32));
    }
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        let after = &rest[i + 1..];
        let end = tag_end(after).ok_or_else(|| format!("an unclosed tag: {after}"))?;
        let tag = &after[..end];
        rest = &after[end + 1..];
        if let Some(name) = tag.strip_prefix('/') {
            if !TAGS.contains(&name.trim()) {
                return Err(format!("</{name}>"));
            }
            continue;
        }
        let mut parts = attributes(tag).into_iter();
        let name = parts.next().unwrap_or_default().to_ascii_lowercase();
        if !TAGS.contains(&name.as_str()) {
            return Err(format!("a <{name}> tag"));
        }
        for a in parts {
            let a = a.split('=').next().unwrap_or("").to_ascii_lowercase();
            if a.starts_with("on") || a == "style" || a == "href" || a == "src" {
                return Err(format!("a {a} attribute in <{tag}>"));
            }
            if !(ATTRS.contains(&a.as_str()) || a.starts_with("data-")) {
                return Err(format!("an attribute {a} in <{tag}>"));
            }
        }
    }
    if rest.contains('>') {
        return Err("a stray >".into());
    }
    Ok(())
}

/// Where a tag that starts after its `<` ends, quotes respected.
#[cfg(test)]
fn tag_end(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '>') => return Some(i),
            _ => {}
        }
    }
    None
}

#[cfg(test)]
fn inside_tag(s: &str, at: usize) -> bool {
    s[..at].rfind('<') > s[..at].rfind('>')
}

/// A tag's name and its attributes, split on spaces outside quotes.
#[cfg(test)]
fn attributes(tag: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quote = None;
    for c in tag.chars() {
        match (quote, c) {
            (None, '"' | '\'') => {
                quote = Some(c);
                out.last_mut().unwrap().push(c);
            }
            (Some(q), c) if c == q => {
                quote = None;
                out.last_mut().unwrap().push(c);
            }
            (None, c) if c.is_whitespace() => {
                if !out.last().unwrap().is_empty() {
                    out.push(String::new());
                }
            }
            _ => out.last_mut().unwrap().push(c),
        }
    }
    out.retain(|s| !s.is_empty());
    out
}

#[cfg(test)]
mod tests {
    use super::super::words::{Line, Outside};
    use super::*;

    fn one(b: Block) -> String {
        block(&b)
    }

    fn post(verb: &'static str, label: &'static str, style: Style) -> Action {
        Action {
            verb,
            label: Words::new(label),
            style,
            target: Target::Post {
                path: "act",
                collect: &[],
            },
        }
    }

    const AT: i64 = 1_768_467_600; // 2026-01-15 09:00 UTC

    #[test]
    fn each_block_draws_as_its_html() {
        let o = |s: &str| Outside::new(s, 100);
        assert_eq!(
            one(Block::Heading(Line::from("Forget ").then(o("milk")))),
            "<h1>Forget <bdi dir=auto>milk</bdi></h1>"
        );
        assert_eq!(one(Block::Subheading("Tasks".into())), "<h2>Tasks</h2>");
        assert_eq!(
            one(Block::Note(Line::from("Asked of ").then(o("max")))),
            "<p class=note>Asked of <bdi dir=auto>max</bdi></p>"
        );
        assert_eq!(
            one(Block::Warn("Check it".into())),
            "<p class=warn><span class=\"ico ico-warning\" aria-hidden=true></span>Check it</p>"
        );
        assert_eq!(
            one(Block::Quote(Outside::lines("a\nb", 100))),
            "<div class=quote><bdi dir=auto>a\nb</bdi></div>"
        );
        assert_eq!(
            one(Block::Fields(vec![
                (
                    "To".into(),
                    Value::Outside(Outside::address("a@b.example", 100))
                ),
                ("Kind".into(), Value::Words("Mail".into())),
                ("When".into(), Value::Time(Time::new(AT, TimeStyle::Date))),
            ])),
            "<dl class=fields><dt>To</dt><dd><div class=value><bdi dir=auto>a@b.example</bdi></div></dd>\
<dt>Kind</dt><dd>Mail</dd><dt>When</dt><dd><time datetime=2026-01-15T09:00:00Z \
data-at=2026-01-15T09:00:00Z data-style=date>15 January 2026</time></dd></dl>"
        );
        assert_eq!(
            one(Block::List {
                rows: vec![Row {
                    title: Line::from(o("Plants")),
                    sub: Some(Line::from("Daily")),
                    actions: vec![],
                    id: None,
                }],
                more: 2,
            }),
            "<div class=list><div class=item><div class=main><b><bdi dir=auto>Plants</bdi></b>\
<small>Daily</small></div></div></div><p class=more>And 2 more</p>"
        );
        assert_eq!(
            one(Block::List {
                rows: vec![],
                more: 0
            }),
            "<div class=list></div>"
        );
        assert_eq!(
            one(Block::Steps(vec![Line::from("One"), Line::from(o("two"))])),
            "<ol class=steps><li>One</li><li><bdi dir=auto>two</bdi></li></ol>"
        );
        assert_eq!(
            one(Block::Details {
                key: "activity",
                summary: "Activity".into(),
                open: true,
                blocks: vec![Block::Note(Line::from("None yet"))],
            }),
            "<details data-k=activity open><summary>Activity</summary>\
<p class=note>None yet</p></details>"
        );
        assert_eq!(
            one(Block::Details {
                key: "k",
                summary: "S".into(),
                open: false,
                blocks: vec![],
            }),
            "<details data-k=k><summary>S</summary></details>"
        );
        assert_eq!(
            one(Block::Code("sesh credential request docs".into())),
            "<pre class=code><code>sesh credential request docs</code></pre>"
        );
        assert_eq!(
            one(Block::Time(Time::new(AT, TimeStyle::DateTime))),
            "<p class=note><time datetime=2026-01-15T09:00:00Z data-at=2026-01-15T09:00:00Z \
data-style=datetime>15 January 2026, 09:00 UTC</time></p>"
        );
        assert_eq!(
            one(Block::Day(Time::new(AT, TimeStyle::Date))),
            "<h2 class=day><time datetime=2026-01-15T09:00:00Z data-at=2026-01-15T09:00:00Z \
data-style=day>Thursday 15 January</time></h2>"
        );
        assert_eq!(
            one(Block::Live),
            "<div class=live><img id=live alt=\"\"></div>"
        );
        // An approval's call: its labels and values are outside text; an
        // extra argument says so; the summary quotes a long text.
        let row = |label: &str, extra, kind, v: &[&str]| CallRow {
            label: Outside::new(label, 100),
            extra,
            kind,
            value: v.iter().map(|x| Outside::whole(x, kind)).collect(),
        };
        let rows = || {
            vec![
                row("To", false, FieldKind::Addresses, &["a@x.org", "<b@x.org>"]),
                row("To</dt>", true, FieldKind::Other, &["x"]),
                row("Body", false, FieldKind::Text, &["hi\nthere"]),
            ]
        };
        assert_eq!(
            one(Block::Call {
                rows: rows(),
                full: true
            }),
            "<dl class=fields><dt><bdi dir=auto>To</bdi></dt><dd><div class=\"value k-addresses\" dir=auto>\
<bdi dir=auto>a@x.org</bdi><br><bdi dir=auto>&lt;b@x.org&gt;</bdi></div></dd>\
<dt><code><bdi dir=auto>To&lt;/dt&gt;</bdi></code> <span class=note>(another argument)</span></dt>\
<dd><div class=\"value k-other\" dir=auto><bdi dir=auto>x</bdi></div></dd>\
<dt><bdi dir=auto>Body</bdi></dt><dd><div class=\"value k-text\" dir=auto><bdi dir=auto>hi\nthere</bdi></div></dd></dl>"
        );
        let sum = one(Block::Call {
            rows: rows(),
            full: false,
        });
        assert!(
            sum.starts_with("<dl class=\"fields sum\"><dt><bdi dir=auto>To</bdi></dt>")
                && sum.ends_with(
                    "</dl><p class=note><bdi dir=auto>Body</bdi></p>\
<div class=quote><bdi dir=auto>hi\nthere</bdi></div>"
                ),
            "{sum}"
        );
        check(&sum).unwrap();
        // A choice's controls are named by the gateway; the text beside
        // them is outside text.
        let picked = one(Block::Pick(vec![
            Pick {
                name: "c0",
                label: Line::from("Post results in"),
                input: PickInput::One(vec![
                    ("o0", Line::from("This chat"), true),
                    ("o1", Line::from("With ").then(o("<b>max")), false),
                ]),
            },
            Pick {
                name: "c1",
                label: Line::from("Loud"),
                input: PickInput::Tick { checked: false },
            },
        ]));
        assert_eq!(
            picked,
            "<div class=form><p>Post results in</p>\
<label class=check><input type=radio name=c0 value=o0 checked> This chat</label>\
<label class=check><input type=radio name=c0 value=o1> With <bdi dir=auto>&lt;b&gt;max</bdi></label>\
<label class=check><input type=checkbox name=c1> Loud</label></div>"
        );
        check(&picked).unwrap();
        // A button that shows a group's other face posts nothing.
        assert_eq!(
            action(&Action {
                verb: "edit_open",
                label: "Edit".into(),
                style: Style::Alt,
                target: Target::Toggle,
            }),
            "<button type=button data-act=edit_open data-toggle class=alt>Edit</button>"
        );
        // A group's buttons send its id; with an editor, a second face.
        assert_eq!(
            one(Block::Group {
                id: RowId::new("s-1"),
                blocks: vec![Block::Note(Line::from("A"))],
                edit: vec![],
            }),
            "<div class=group data-id=s-1><p class=note>A</p></div>"
        );
        assert_eq!(
            one(Block::Group {
                id: None,
                blocks: vec![Block::Note(Line::from("A"))],
                edit: vec![Block::Note(Line::from("B"))],
            }),
            "<div class=group><div class=view><p class=note>A</p></div>\
<div class=edit hidden><p class=note>B</p></div></div>"
        );
        assert_eq!(
            one(Block::Buttons {
                actions: vec![post("approve", "Approve", Style::Main)],
                expires: Some(Time::new(AT, TimeStyle::DateTime)),
            }),
            "<div class=row><button type=button data-act=approve data-path=act>Approve</button>\
<span class=exp>Expires <time datetime=2026-01-15T09:00:00Z data-at=2026-01-15T09:00:00Z \
data-style=datetime>15 January 2026, 09:00 UTC</time></span></div>"
        );
    }

    #[test]
    fn form_fields_draw_as_controls_with_the_gateways_labels() {
        let f = |id, label: &'static str, input| Field {
            id,
            label: label.into(),
            input,
        };
        assert_eq!(
            one(Block::Form(vec![
                f(
                    "username",
                    "Username",
                    Input::Text {
                        value: None,
                        max: 200
                    }
                ),
                f("password", "Password", Input::Password { max: 500 }),
            ])),
            "<div class=form><label class=field><span>Username</span><input type=text id=username \
name=username maxlength=200 autocomplete=off></label><label class=field>\
<span>Password</span><input type=password id=password name=password maxlength=500 \
autocomplete=off></label></div>"
        );
        assert_eq!(
            field(&f(
                "quiet_from",
                "From",
                Input::Time {
                    value: Some((7, 5))
                }
            )),
            "<label class=field><span>From</span><input type=time id=quiet_from name=quiet_from \
value=\"07:05\"></label>"
        );
        assert_eq!(
            field(&f(
                "daily_max",
                "At most",
                Input::Number {
                    value: 5000,
                    min: 0,
                    max: 1000
                }
            )),
            "<label class=field><span>At most</span><input type=number id=daily_max \
name=daily_max min=0 max=1000 value=1000></label>"
        );
        assert_eq!(
            field(&f(
                "results_on",
                "Results",
                Input::Checkbox { checked: true }
            )),
            "<label class=check><input type=checkbox id=results_on name=results_on checked> \
Results</label>"
        );
        assert_eq!(
            field(&f(
                "narrow",
                "Only this",
                Input::Radio {
                    group: "scope",
                    checked: false
                }
            )),
            "<label class=check><input type=radio id=narrow name=scope value=narrow> \
Only this</label>"
        );
        // A value to edit is kept exactly, and can't close its control.
        assert_eq!(
            field(&f(
                "text",
                "Text",
                Input::TextArea {
                    value: Some(Outside::lines("</textarea><b>\u{202E}", 100)),
                    max: 2000
                }
            )),
            "<label class=field><span>Text</span><textarea id=text name=text maxlength=2000>\
&lt;/textarea&gt;&lt;b&gt;&#x202E;</textarea></label>"
        );
        assert_eq!(
            field(&f(
                "u",
                "U",
                Input::Text {
                    value: Some(Outside::new("\" onfocus=\"x", 100)),
                    max: 9
                }
            )),
            "<label class=field><span>U</span><input type=text id=u name=u maxlength=9 \
autocomplete=off value=\"&quot; onfocus=&quot;x\"></label>"
        );
    }

    #[test]
    fn actions_carry_what_the_card_script_reads() {
        assert_eq!(
            action(&post("keep", "Keep", Style::Alt)),
            "<button type=button data-act=keep data-path=act class=alt>Keep</button>"
        );
        assert_eq!(
            action(&post("run", "Run now", Style::Small)),
            "<button type=button data-act=run data-path=act class=sm>Run now</button>"
        );
        assert_eq!(
            action(&Action {
                verb: "save",
                label: "Save".into(),
                style: Style::Main,
                target: Target::Post {
                    path: "settings",
                    collect: &["quiet_from", "quiet_to"],
                },
            }),
            "<button type=button data-act=save data-collect=\"quiet_from quiet_to\" \
data-path=settings>Save</button>"
        );
        assert_eq!(
            action(&Action {
                verb: "forget",
                label: "Forget".into(),
                style: Style::Danger {
                    ask: "Forget this login? Your agent can't log in there.".into(),
                    go: "Forget it".into(),
                    keep: "Keep".into(),
                },
                target: Target::Post {
                    path: "act",
                    collect: &[],
                },
            }),
            "<button type=button data-act=forget data-path=act class=danger data-danger \
data-ask=\"Forget this login? Your agent can&#39;t log in there.\" data-go=\"Forget it\" \
data-keep=\"Keep\">Forget</button>"
        );
        assert_eq!(
            action(&Action {
                verb: "replace",
                label: "Replace".into(),
                style: Style::Small,
                target: Target::Replace {
                    path: "act",
                    kind: CardKind::SiteLogin,
                },
            }),
            "<button type=button data-act=replace data-replace=/credential-card/ data-path=act \
class=sm>Replace</button>"
        );
        // Going to another card with the same grant posts nothing.
        assert_eq!(
            action(&Action {
                verb: "show",
                label: "Show".into(),
                style: Style::Main,
                target: Target::Replace {
                    path: "",
                    kind: CardKind::Memory,
                },
            }),
            "<button type=button data-act=show data-replace=/memory-card/>Show</button>"
        );
    }

    #[test]
    fn a_row_carries_its_id_and_a_card_its_polling() {
        let r = Row {
            title: Line::from("shop.example"),
            sub: None,
            actions: vec![post("forget", "Forget", Style::Small)],
            id: RowId::new("shop.example"),
        };
        assert_eq!(
            row(&r),
            "<div class=item data-id=shop.example><div class=main><b>shop.example</b></div>\
<div class=acts><button type=button data-act=forget data-path=act class=sm>Forget</button>\
</div></div>"
        );
        // An id is never outside text: only safe characters make one.
        for bad in [
            "",
            "a b",
            "a\"b",
            "a<b",
            "é",
            "a'b",
            "a/b",
            &"x".repeat(201),
        ] {
            assert!(RowId::new(bad).is_none(), "{bad}");
        }
        assert_eq!(
            card(&Card::new(CardKind::Memory, "Memory").touch()),
            "<div id=card class=touch><p class=who><span class=\"ico ico-psychology\" aria-hidden=true></span>\
Memory</p><p id=result role=status></p></div>"
        );
        assert_eq!(
            card(&Card::new(CardKind::Approval, "Approval").poll(3)),
            "<div id=card data-poll=3><p class=who><span class=\"ico ico-verified_user\" aria-hidden=true></span>\
Approval</p><p id=result role=status></p></div>"
        );
        assert_eq!(
            card(
                &Card::new(CardKind::Memory, "Memory")
                    .with(Block::Heading(Line::from("Your memories")))
            ),
            "<div id=card><p class=who><span class=\"ico ico-psychology\" aria-hidden=true></span>Memory</p>\
<h1>Your memories</h1><p id=result role=status></p></div>"
        );
    }

    #[test]
    fn a_card_shows_its_icon_before_its_label_and_nothing_else() {
        // An approval's icon is its connector's; the kind's otherwise.
        for (c, name) in [
            ("browser", "language"),
            ("feeds", "rss_feed"),
            ("<b>x", "verified_user"),
        ] {
            let html = card(&Card::approval(c, "Approval Required"));
            assert!(
                html.starts_with(&format!(
                    "<div id=card><p class=who><span class=\"ico ico-{name}\" aria-hidden=true></span>Approval Required</p>"
                )),
                "{html}"
            );
            assert_eq!(html.matches("<span").count(), 1, "{html}");
            check(&html).unwrap();
            assert!(!html.contains("<b>x"));
        }
        for k in CardKind::ALL {
            let html = card(&Card::new(k, "Label"));
            assert!(
                html.contains(&format!("<p class=who>{}Label</p>", k.icon().html())),
                "{html}"
            );
            check(&html).unwrap();
        }
        // A warning inside a card shows its own icon.
        assert_eq!(
            one(Block::Warn(Words::new("Careful"))),
            "<p class=warn><span class=\"ico ico-warning\" aria-hidden=true></span>Careful</p>"
        );
        // The check takes the icon's span and no other new attribute.
        check("<span class=\"ico ico-mail\" aria-hidden=true></span>").unwrap();
        assert!(check("<span class=ico aria-label=x></span>").is_err());
        assert!(check("<span class=ico title=x></span>").is_err());
    }

    #[test]
    fn no_card_draws_a_link_a_script_an_event_or_a_style_from_outside_text() {
        // Every block, every place outside text may go, filled with text
        // that tries to be markup, a link, a script, an event or a style.
        for (f, h) in super::super::fixtures::hostile()
            .iter()
            .zip(super::super::fixtures::hostile_texts())
        {
            let html = card(&f.content);
            check(&html).unwrap_or_else(|e| panic!("{h:?}: {e}\n{html}"));
            if h.contains('<') {
                assert!(!html.contains(&h), "{h} drawn as markup");
            }
        }
    }

    #[test]
    fn the_check_finds_what_it_must() {
        for (bad, why) in [
            ("<div><a href=x>x</a></div>", "a link"),
            ("<p>x</p><script>1</script>", "a script"),
            ("<img src=x onerror=alert(1)>", "an event"),
            ("<p style=\"color:red\">x</p>", "a style"),
            ("<p>a<iframe></iframe></p>", "an unknown tag"),
            ("<p title=x>a</p>", "an unknown attribute"),
            ("<p>a\u{202E}b</p>", "a raw direction character"),
            ("<p>a</p><b", "an unclosed tag"),
            ("<button data-act=x onclick='y'>a</button>", "an event"),
        ] {
            assert!(check(bad).is_err(), "{why}: {bad}");
        }
        check("<p class=note>&lt;a href=x&gt; javascript:x</p>").unwrap();
    }
}
