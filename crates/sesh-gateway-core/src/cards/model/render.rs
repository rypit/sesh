//! A `Card` drawn as HTML (specs/035 research.md R1): one function a
//! block, every text through `words`' one escape. What comes out is the
//! whole `#card`, the shell's and every `/state` answer's alike, which
//! the card script puts in place and wires by its data attributes
//! (contracts/card-page.md). Nothing here writes a link, a script, an
//! event attribute or a style attribute, and no outside text reaches an
//! attribute.

use super::words::{Clock, Outside, Slot, Time, TimeStyle, Words, escape_value};
use super::*;

/// The clock a card's times are read against, while it is drawn.
type Ck<'a> = Option<&'a Clock>;

/// The whole card: `#card`, its kind line, its blocks and the line that
/// says what happened (`#result`; on the live view, right under its
/// picture, where the stream says how things stand).
pub fn card(c: &Card) -> String {
    let ck = c.clock.as_ref();
    let poll = c
        .poll
        .map(|s| format!(" data-poll={s}"))
        .unwrap_or_default();
    let touch = if c.touch { " class=touch" } else { "" };
    let by =
        c.by.as_ref()
            .map(|l| format!("<span class=by>{}</span>", l.html_at(ck)))
            .unwrap_or_default();
    // How long a decision is open, beside who asks: the top line, where
    // it costs no line of its own (specs/101).
    let exp = c
        .blocks
        .iter()
        .find_map(|b| match b {
            Block::Buttons {
                expires: Some(t), ..
            } => Some(format!(
                "<span class=by>{}</span>",
                Words::fill(
                    "Expires {}",
                    vec![Slot::Time(Time::new(t.at, TimeStyle::Relative))]
                )
                .html_at(ck)
            )),
            _ => None,
        })
        .unwrap_or_default();
    let live = c.blocks.iter().any(|b| matches!(b, Block::Live));
    let body = blocks(&c.blocks, ck);
    let result = "<p id=result role=status></p>";
    let body = if live {
        body.replacen(LIVE, &format!("{LIVE}{result}"), 1)
    } else {
        format!("{body}{result}")
    };
    format!(
        "<div id=card{touch}{poll}><p class=who>{}{}{by}{exp}</p>{body}</div>",
        c.icon.html(),
        c.label.html(),
    )
}

/// The picture the stream fills, and over it the pointer the stream
/// places (specs/049): hidden until the gateway says where it is.
const LIVE: &str =
    "<div class=live><img id=live alt=\"\"><span id=pointer class=pointer hidden></span></div>";

pub(crate) fn blocks(bs: &[Block], ck: Ck) -> String {
    bs.iter().map(|b| block(b, ck)).collect()
}

fn block(b: &Block, ck: Ck) -> String {
    match b {
        Block::Heading(l) => format!("<h1>{}</h1>", l.html_at(ck)),
        Block::Subheading(w) => format!("<h2>{}</h2>", w.html_at(ck)),
        Block::Note(l) => format!("<p class=note>{}</p>", l.html_at(ck)),
        Block::State { icon, said } => {
            // The words in one piece: the line is laid out as its icon
            // and its words, never a column a part of them.
            format!(
                "<p class=state>{}<span>{}</span></p>",
                icon.html(),
                said.html_at(ck)
            )
        }
        Block::Warn(w) => format!(
            "<p class=warn>{}{}</p>",
            super::icon::Icon::Warning.html(),
            w.html_at(ck)
        ),
        Block::Quote(o) => quote(o, ck),
        Block::Fields(fs) => fields(fs, ck),
        Block::Ticks {
            name,
            heading,
            tally,
            rows,
        } => {
            let name = escape_value(name);
            let mut out = String::new();
            if !tally.is_empty() {
                out.push_str(&format!(
                    "<div class=tally><p class=label>{}</p>",
                    heading.html_at(ck)
                ));
                for t in tally {
                    out.push_str(&format!(
                        "<div><span>{}{}</span><span>{}</span></div>",
                        t.label.html_at(ck),
                        t.note
                            .as_ref()
                            .map(|n| format!("<small>{}</small>", n.html_at(ck)))
                            .unwrap_or_default(),
                        t.count
                    ));
                }
                out.push_str("</div>");
            }
            out.push_str("<ol class=ticks>");
            for r in rows {
                out.push_str(&format!(
                    "<li><label class=check><input type=checkbox name={name} value={}{}> <span>{}{}</span></label>{}</li>",
                    r.value,
                    if r.checked { " checked" } else { "" },
                    r.title.html_at(ck),
                    r.line
                        .as_ref()
                        .map(|l| format!("<small>{}</small>", l.html_at(ck)))
                        .unwrap_or_default(),
                    r.note
                        .as_ref()
                        .map(|n| format!("<p class=note>{}</p>", n.html_at(ck)))
                        .unwrap_or_default(),
                ));
            }
            out.push_str("</ol>");
            out
        }
        Block::List { rows, more } => {
            let mut out = String::from("<div class=list>");
            for r in rows {
                out.push_str(&row(r, ck));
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
                .map(|l| format!("<li>{}</li>", l.html_at(ck)))
                .collect::<String>()
        ),
        Block::Track(stages) => track(stages, ck),
        Block::Details {
            key,
            summary,
            open,
            blocks: inner,
        } => details(key, *open, &summary.html_at(ck), &blocks(inner, ck)),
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
                format!("<div class=group{id}>{}</div>", blocks(inner, ck))
            } else {
                format!(
                    "<div class=group{id}><div class=view>{}</div><div class=edit hidden>{}</div></div>",
                    blocks(inner, ck),
                    blocks(edit, ck)
                )
            }
        }
        Block::Scroll(inner) => format!("<div class=scroll>{}</div>", blocks(inner, ck)),
        // Its expiry is drawn on the card's top line (`card`).
        Block::Buttons { actions, .. } => {
            let decide = actions.iter().any(|a| matches!(a.style, Style::Main));
            format!(
                "<div class=\"row{}\">{}</div>",
                if decide { " decide" } else { "" },
                actions.iter().map(action).collect::<String>()
            )
        }
        Block::Code(w) => format!("<pre class=code><code>{}</code></pre>", w.html_at(ck)),
        Block::Time(t) => format!("<p class=note>{}</p>", t.html_at(ck)),
        Block::Day(t) => format!(
            "<h2 class=day>{}</h2>",
            Time::new(t.at, TimeStyle::Day).html_at(ck)
        ),
        Block::Live => LIVE.into(),
        Block::Call(rows) => {
            let mut out = String::from("<dl class=call>");
            for r in rows {
                let label = match &r.label {
                    CallLabel::Ours(w) => w.html_at(ck),
                    CallLabel::Theirs(o) => format!("<code>{}</code>", o.html()),
                };
                out.push_str(&format!(
                    "<div><dt>{label}</dt><dd>{}</dd></div>",
                    lines(&r.value)
                ));
            }
            out.push_str("</dl>");
            out
        }
        Block::Pick(ps) => format!(
            "<div class=form>{}</div>",
            ps.iter().map(|p| pick(p, ck)).collect::<String>()
        ),
        Block::Forecast(f) => forecast(f, ck),
        Block::Route(r) => route(r, ck),
    }
}

/// Whole degrees as a forecast shows them: "72°", "-3°". A number, never
/// text: nothing to escape.
fn degrees(n: i64) -> String {
    format!("{n}°")
}

/// A chance of rain or snow, under its icon.
fn wet(w: Option<u8>) -> String {
    w.map(|w| format!("<small class=wet>{}%</small>", w.min(100)))
        .unwrap_or_default()
}

/// Where `n` falls between `lo` and `hi`, in twentieths: the class a
/// bar's end or its dot takes (`f0`…`f20`, `t1`…`t20` in the forecast's
/// sheet). With no span, the whole track.
fn twentieth(n: i64, lo: i64, hi: i64) -> i64 {
    if hi <= lo {
        return 0;
    }
    ((n.clamp(lo, hi) - lo) * 20 + (hi - lo) / 2) / (hi - lo)
}

/// The weather in one place (specs/097): the place, the temperature now
/// beside its icon, a line of words and one of facts, the hours across,
/// the days down, each with a bar from its low to its high placed on the
/// span of all of them, today's with a dot where it is now, and the
/// source. No style attribute: a bar's ends are classes.
fn forecast(f: &Forecast, ck: Ck) -> String {
    let mut out = String::from("<div class=fc>");
    if let Some(p) = &f.place {
        out.push_str(&format!("<p class=place>{}</p>", p.html()));
    }
    if let Some(n) = f.now {
        out.push_str(&format!(
            "<div class=now><p class=deg>{}</p>{}</div>",
            degrees(n),
            f.icon.html()
        ));
    }
    if !f.said.is_empty() {
        out.push_str(&format!("<p class=said>{}</p>", f.said.html_at(ck)));
    }
    if !f.facts.is_empty() {
        let facts: Vec<String> = f.facts.iter().map(|w| w.html_at(ck)).collect();
        out.push_str(&format!("<p class=facts>{}</p>", facts.join(" · ")));
    }
    if !f.hours.is_empty() {
        out.push_str(&format!(
            "<h2>{}</h2><ol class=hours>",
            f.hours_title.html_at(ck)
        ));
        for h in &f.hours {
            out.push_str(&format!(
                "<li><small>{}</small><span class=g>{}{}</span><b>{}</b></li>",
                h.at.html_at(ck),
                h.icon.html(),
                wet(h.wet),
                h.degrees.map(degrees).unwrap_or_default()
            ));
        }
        out.push_str("</ol>");
    }
    if !f.days.is_empty() {
        let lo = f.days.iter().map(|d| d.low.min(d.high)).min().unwrap_or(0);
        let hi = f.days.iter().map(|d| d.high.max(d.low)).max().unwrap_or(0);
        out.push_str(&format!(
            "<h2>{}</h2><ol class=days>",
            f.days_title.html_at(ck)
        ));
        for (i, d) in f.days.iter().enumerate() {
            let (a, b) = (d.low.min(d.high), d.high.max(d.low));
            let (mut from, mut to) = (twentieth(a, lo, hi), twentieth(b, lo, hi));
            if hi <= lo {
                to = 20;
            } else if to <= from {
                // A day with one temperature still shows a mark.
                if to < 20 {
                    to = from + 1;
                } else {
                    from = to - 1;
                }
            }
            let dot = match (i, f.now) {
                (0, Some(n)) => format!("<span class=\"dot f{}\"></span>", twentieth(n, lo, hi)),
                _ => String::new(),
            };
            out.push_str(&format!(
                "<li><b>{}</b><span class=g>{}{}</span><span class=lo>{}</span>\
<span class=bar aria-hidden=true><span class=\"f{from} t{to}\"></span>{dot}</span><span class=hi>{}</span></li>",
                d.day.html_at(ck),
                d.icon.html(),
                wet(d.wet),
                degrees(d.low),
                degrees(d.high)
            ));
        }
        out.push_str("</ol>");
    }
    if !f.source.is_empty() {
        out.push_str(&format!("<p class=src>{}</p>", f.source.html_at(ck)));
    }
    out.push_str("</div>");
    out
}

/// A route's box: 320 by 180, with a margin of 16 round its line.
const MAP_W: f64 = 320.0;
const MAP_H: f64 = 180.0;
const MAP_PAD: f64 = 16.0;

/// A route's line, (longitude, latitude), in the box: Web Mercator, north
/// up, fitted to the box less its margin and centred. One point, or
/// none, is the middle.
fn fit(line: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let merc = |(lon, lat): (f64, f64)| {
        let lat = lat.clamp(-85.0, 85.0).to_radians();
        (
            lon,
            (std::f64::consts::FRAC_PI_4 + lat / 2.0)
                .tan()
                .ln()
                .to_degrees(),
        )
    };
    let pts: Vec<(f64, f64)> = line.iter().copied().map(merc).collect();
    let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for &(x, y) in &pts {
        (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
    }
    let (dx, dy) = (x1 - x0, y1 - y0);
    let (w, h) = (MAP_W - 2.0 * MAP_PAD, MAP_H - 2.0 * MAP_PAD);
    let scale = match (dx > 0.0, dy > 0.0) {
        (true, true) => (w / dx).min(h / dy),
        (true, false) => w / dx,
        (false, true) => h / dy,
        (false, false) => 0.0,
    };
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    pts.into_iter()
        .map(|(x, y)| {
            (
                MAP_W / 2.0 + (x - cx) * scale,
                MAP_H / 2.0 - (y - cy) * scale,
            )
        })
        .collect()
}

/// How long, large: "<b>14</b> min", "<b>1</b> h <b>25</b> min",
/// "<b>2</b> h". Numbers and the gateway's own two words.
fn duration(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("<b>{m}</b> min"),
        (h, 0) => format!("<b>{h}</b> h"),
        (h, m) => format!("<b>{h}</b> h <b>{m}</b> min"),
    }
}

/// A route (specs/098): where to and from, the minutes beside the mode's
/// icon, a line of words and a quiet one, the map's box holding the plain
/// line, and the steps under a fold. The box's `data-line` holds the
/// line's numbers for the map's script (ADR 0095): numbers alone, as is
/// every attribute here; no address, no style attribute.
fn route(r: &Route, ck: Ck) -> String {
    let mut out = format!("<div class=rt><p class=to>{}</p>", r.to.html());
    if !r.under.is_empty() {
        out.push_str(&format!("<p class=under>{}</p>", r.under.html_at(ck)));
    }
    out.push_str(&format!(
        "<div class=now><p class=dur>{}</p>{}</div>",
        duration(r.minutes),
        r.icon.html()
    ));
    if !r.said.is_empty() {
        out.push_str(&format!("<p class=said>{}</p>", r.said.html_at(ck)));
    }
    if let Some(q) = &r.quiet {
        out.push_str(&format!("<p class=quiet>{}</p>", q.html_at(ck)));
    }
    if !r.line.is_empty() {
        let line: Vec<String> = r
            .line
            .iter()
            .map(|(lon, lat)| format!("{lon:.5},{lat:.5}"))
            .collect();
        let pts = fit(&r.line);
        let points: Vec<String> = pts.iter().map(|(x, y)| format!("{x:.1},{y:.1}")).collect();
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        let walk = if r.dotted { " data-walk" } else { "" };
        let class = if r.dotted { " class=walk" } else { "" };
        out.push_str(&format!(
            "<div class=map data-line=\"{}\"{walk}><svg viewBox=\"0 0 {MAP_W} {MAP_H}\" aria-hidden=true{class}>\
<polyline class=ln points=\"{}\"></polyline><circle class=a cx={:.1} cy={:.1} r=6></circle>\
<circle class=b cx={:.1} cy={:.1} r=6></circle></svg></div>",
            line.join(" "),
            points.join(" "),
            a.0,
            a.1,
            b.0,
            b.1
        ));
    }
    if !r.steps.is_empty() {
        let mut inner = String::from("<ol class=turns>");
        for t in &r.steps {
            let far = t
                .far
                .as_ref()
                .map(|w| format!("<small>{}</small>", w.html_at(ck)))
                .unwrap_or_default();
            inner.push_str(&format!(
                "<li>{}<span>{}</span>{far}</li>",
                t.icon.html(),
                t.said.html_at(ck)
            ));
        }
        inner.push_str("</ol>");
        out.push_str(&details(
            "steps",
            r.open,
            &r.steps_title.html_at(ck),
            &inner,
        ));
    }
    out.push_str("</div>");
    out
}

/// A value's lines, each outside text.
fn lines(v: &[Outside]) -> String {
    v.iter().map(Outside::html).collect::<Vec<_>>().join("<br>")
}

/// A thing drawn as itself: its icon in a tile, its title, a quiet line
/// under it.
fn thing(icon: super::icon::Icon, title: String, sub: String) -> String {
    let sub = if sub.is_empty() {
        sub
    } else {
        format!("<small>{sub}</small>")
    };
    format!(
        "<div class=thing><span class=tile>{}</span><div class=main><b>{title}</b>{sub}</div></div>",
        icon.html()
    )
}

/// A quoted value longer than its box shows whole: more characters or
/// more lines than these (specs/071, threat model F20).
const LONG_CHARS: usize = 1_000;
const LONG_LINES: usize = 20;

/// Quoted outside text, in its box; a long one says, above it, how long
/// it is and that the box scrolls.
fn quote(o: &Outside, ck: Ck) -> String {
    let t = o.text();
    let (chars, lines) = (t.chars().count(), t.lines().count());
    if chars <= LONG_CHARS && lines <= LONG_LINES {
        return format!("<div class=quote>{}</div>", o.html());
    }
    // Said to scroll, so it may: a shorter box, to fit a phone (specs/101).
    let shown = format!("<div class=\"quote long\">{}</div>", o.html());
    let template = if lines == 1 {
        "Long: {} characters on 1 line. Read all of it: the box scrolls."
    } else {
        "Long: {} characters on {} lines. Read all of it: the box scrolls."
    };
    let said = Words::fill(
        template,
        vec![Slot::Num(chars as i64), Slot::Num(lines as i64)],
    );
    format!(
        "<p class=warn>{}{}</p>{shown}",
        super::icon::Icon::Warning.html(),
        said.html_at(ck)
    )
}

/// Steps down one line, each with its mark: a job's, or a plan's.
/// Steps past this many, not counting a finished one (a line), are in a
/// box that scrolls, said above it, so the card fits a phone (specs/101).
const LONG_STEPS: usize = 4;

fn track(stages: &[Stage], ck: Ck) -> String {
    // A finished step is one line; the rest count toward the box.
    let tall = stages
        .iter()
        .filter(|s| !matches!(s.mark, Mark::Proven) || (s.about.is_none() && s.under.is_none()))
        .count();
    let (said, class) = if tall > LONG_STEPS {
        let n = Slot::Num(stages.len() as i64);
        (
            format!(
                "<p class=hint>{}</p>",
                Words::fill("{} steps: the list scrolls.", vec![n]).html_at(ck)
            ),
            "\"track long\"",
        )
    } else {
        (String::new(), "track")
    };
    format!(
        "{said}<ol class={class}>{}</ol>",
        stages
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let p = |l: &Option<Line>| {
                    l.as_ref()
                        .map(|l| format!("<p>{}</p>", l.html_at(ck)))
                        .unwrap_or_default()
                };
                let title = format!("<b>{}</b>", s.title.html_at(ck));
                let lines = format!("{}{}", p(&s.about), p(&s.under));
                // A finished step is its title, its lines a tap away
                // (specs/101).
                let body = if matches!(s.mark, Mark::Proven) && !lines.is_empty() {
                    details(&format!("step-{i}"), false, &title, &lines)
                } else {
                    format!("{title}{lines}")
                };
                format!(
                    "<li class={}><span class=m></span>{body}</li>",
                    s.mark.class()
                )
            })
            .collect::<String>()
    )
}

/// Whether a fact's value is short enough to sit beside its label on a
/// phone (specs/101): plain text of a few words a line, a time or a
/// thing (a file, a site, a schedule). A quote, a plan or a sentence
/// keeps its width, under it.
fn short(v: &Value) -> bool {
    const MAX: usize = 48;
    let fits = |s: &str| s.chars().count() <= MAX;
    match v {
        Value::Outside(o) => fits(o.text()),
        Value::Lines(ls) => ls.iter().all(|o| fits(o.text())),
        Value::Words(w) => fits(&w.text()),
        Value::Line(l) => fits(&l.text()),
        Value::Time(_) | Value::File(_) | Value::Site(_) | Value::Schedule(_) => true,
        Value::Quote(_) | Value::Track(_) => false,
    }
}

fn value(v: &Value, ck: Ck) -> String {
    match v {
        Value::Track(stages) => track(stages, ck),
        Value::Outside(o) => o.html(),
        Value::Lines(ls) => lines(ls),
        Value::Quote(o) => quote(o, ck),
        Value::Words(w) => w.html_at(ck),
        Value::Line(l) => l.html_at(ck),
        Value::Time(t) => t.html_at(ck),
        Value::File(f) => match &f.name {
            Some(name) => {
                let mut sub = f.kind.words().html();
                if let Some(n) = f.size {
                    sub.push_str(&Words::fill(" · {}", vec![Slot::Bytes(n)]).html());
                }
                thing(f.kind.icon(), name.html(), sub)
            }
            None => thing(
                f.kind.icon(),
                Words::new("A file").html(),
                format!(
                    "<span class=bad>{}</span>",
                    Words::new("No longer available").html()
                ),
            ),
        },
        Value::Site(s) => {
            let (title, sub) = match &s.host {
                Some(h) if h.as_str() == s.address.text() => {
                    (escape_value(h.as_str()), String::new())
                }
                Some(h) => (escape_value(h.as_str()), s.address.html()),
                None => (s.address.html(), String::new()),
            };
            thing(super::icon::Icon::Language, title, sub)
        }
        Value::Schedule(s) => thing(
            super::icon::Icon::EventRepeat,
            s.name.as_ref().map(Outside::html).unwrap_or_default(),
            s.when.html_at(ck),
        ),
    }
}

/// Facts, each under its label.
fn fields(fs: &[Fact], ck: Ck) -> String {
    let mut out = String::from("<dl class=fields>");
    for f in fs {
        let label = f
            .label
            .as_ref()
            .map(|l| format!("<dt>{}</dt>", l.html_at(ck)))
            .unwrap_or_default();
        // A short value sits beside its label, one line a fact; a quote
        // or a plan keeps its width, under it (specs/101).
        let side = f.label.is_some() && short(&f.value);
        out.push_str(&format!(
            "<div{}>{label}<dd>{}</dd></div>",
            if side { " class=in" } else { "" },
            value(&f.value, ck)
        ));
    }
    out.push_str("</dl>");
    out
}

fn pick(p: &Pick, ck: Ck) -> String {
    let name = escape_value(p.name);
    match &p.input {
        PickInput::Tick { checked } => format!(
            "<label class=check><input type=checkbox name={name}{}> <span>{}</span></label>",
            if *checked { " checked" } else { "" },
            p.label.html_at(ck)
        ),
        PickInput::One(options) => {
            let mut out = format!("<div class=one><p class=label>{}</p>", p.label.html_at(ck));
            for (value, label, checked) in options {
                out.push_str(&format!(
                    "<label class=opt><input type=radio name={name} value={}{}> <span>{}</span></label>",
                    escape_value(value),
                    if *checked { " checked" } else { "" },
                    label.html_at(ck)
                ));
            }
            out.push_str("</div>");
            out
        }
    }
}

/// A disclosure: its summary with the turning arrow, its inside hidden
/// until opened. `key` keeps it open or shut across a redraw.
fn details(key: &str, open: bool, summary: &str, inner: &str) -> String {
    format!(
        "<details data-k={}{}><summary>{summary}{}</summary><div class=more-in>{inner}</div></details>",
        escape_value(key),
        if open { " open" } else { "" },
        super::icon::Icon::ExpandMore.html(),
    )
}

fn row(r: &Row, ck: Ck) -> String {
    let id =
        r.id.as_ref()
            .map(|i| format!(" data-id={}", escape_value(i.as_str())))
            .unwrap_or_default();
    let sub = r
        .sub
        .as_ref()
        .map(|s| format!("<small>{}</small>", s.html_at(ck)))
        .unwrap_or_default();
    let more = if r.more.is_empty() {
        String::new()
    } else {
        let key = match &r.id {
            Some(i) => format!("more-{}", i.as_str()),
            None => "more".into(),
        };
        let inner = format!(
            "<div class=acts>{}</div>",
            r.more.iter().map(action).collect::<String>()
        );
        details(&key, false, &Words::new("More").html(), &inner)
    };
    let acts = if r.actions.is_empty() && more.is_empty() {
        String::new()
    } else {
        format!(
            "<div class=acts>{}{more}</div>",
            r.actions.iter().map(action).collect::<String>()
        )
    };
    format!(
        "<div class=item{id}><div class=main><b>{}</b>{sub}</div>{acts}</div>",
        r.title.html_at(ck)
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
        Target::Replace { path, to } => {
            attrs.push_str(&format!(" data-replace={}", escape_value(to)));
            path
        }
        Target::Toggle => {
            attrs.push_str(" data-toggle");
            &""
        }
        // The core answers with the other card's address, a grant issued
        // then; the script goes there only if it is a card's.
        Target::Open => {
            attrs.push_str(" data-replace=/c/");
            &"act"
        }
        // The core answers with a window's address of its own, under
        // `to`; the script opens nothing else.
        Target::Leave { to } => {
            attrs.push_str(&format!(" data-leave={}", escape_value(to)));
            &"act"
        }
        // The core answers with the outside address the person chose to
        // open; the script opens nothing but a web one.
        Target::Out => {
            attrs.push_str(" data-out");
            &"act"
        }
        // The same, in a tab of its own wherever the card is.
        Target::Beside => {
            attrs.push_str(" data-out=beside");
            &"act"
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
#[cfg(any(test, feature = "testing"))]
pub fn check(html: &str) -> Result<(), String> {
    const TAGS: &[&str] = &[
        "div", "p", "h1", "h2", "b", "small", "span", "bdi", "details", "summary", "dl", "dt",
        "dd", "ol", "li", "label", "input", "textarea", "button", "pre", "code", "time", "img",
        "mark", "sup", "br", "svg", "polyline", "circle",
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
        // A route's plain line (specs/098): numbers alone.
        "viewbox",
        "points",
        "cx",
        "cy",
        "r",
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
#[cfg(any(test, feature = "testing"))]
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

#[cfg(any(test, feature = "testing"))]
fn inside_tag(s: &str, at: usize) -> bool {
    s[..at].rfind('<') > s[..at].rfind('>')
}

/// A tag's name and its attributes, split on spaces outside quotes.
#[cfg(any(test, feature = "testing"))]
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
    use super::super::words::{Clock, Line, Outside};
    use super::*;
    use crate::cards::model::icon::Icon;

    fn one(b: Block) -> String {
        block(&b, None)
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
            one(Block::State {
                icon: Icon::CheckCircle,
                said: Line::from("You approved this."),
            }),
            "<p class=state><span class=\"ico ico-check_circle\" aria-hidden=true></span>\
<span>You approved this.</span></p>"
        );
        // Its words are one piece beside the icon, also where a time or
        // outside text is among them: the line's parts never fall into
        // columns of their own (specs/126).
        let timed = one(Block::State {
            icon: Icon::Schedule,
            said: Line::from(Words::fill(
                "Ended {} on {}",
                vec![
                    Slot::Time(Time::new(AT, TimeStyle::DateTime)),
                    Slot::Host(Host::new("library.example").unwrap()),
                ],
            )),
        });
        assert!(
            timed.starts_with(
                "<p class=state><span class=\"ico ico-schedule\" aria-hidden=true></span><span>Ended <time "
            ) && timed.ends_with("</time> on library.example</span></p>"),
            "{timed}"
        );
        assert_eq!(
            one(Block::Warn("Check it".into())),
            "<p class=warn><span class=\"ico ico-warning\" aria-hidden=true></span>Check it</p>"
        );
        assert_eq!(
            one(Block::Quote(Outside::lines("a\nb", 100))),
            "<div class=quote><bdi dir=auto>a\nb</bdi></div>"
        );
        // Facts are drawn as what they are, never in a box of their own:
        // a short one beside its label (`in`), a quote under it
        // (specs/101).
        assert_eq!(
            one(Block::Fields(vec![
                Fact::new(
                    "Host",
                    Value::Outside(Outside::address("shop.example", 100))
                ),
                Fact::new("Kind", Value::Words("Page".into())),
                Fact::new("When", Value::Time(Time::new(AT, TimeStyle::Date))),
                Fact::new("Asked", Value::Quote(Outside::lines("x\ny", 100))),
            ])),
            "<dl class=fields><div class=in><dt>Host</dt><dd><bdi dir=auto>shop.example</bdi></dd></div>\
<div class=in><dt>Kind</dt><dd>Page</dd></div><div class=in><dt>When</dt><dd><time datetime=2026-01-15T09:00:00Z \
data-at=2026-01-15T09:00:00Z data-style=date>15 January 2026</time></dd></div>\
<div><dt>Asked</dt><dd><div class=quote><bdi dir=auto>x\ny</bdi></div></dd></div></dl>"
        );
        // A sentence is no short fact: it keeps its width, under its label.
        let long = "a".repeat(49);
        let html = one(Block::Fields(vec![
            Fact::new("Fits", Value::Outside(Outside::new(&long[..48], 100))),
            Fact::new("Long", Value::Outside(Outside::new(&long, 100))),
        ]));
        assert!(html.contains("<div class=in><dt>Fits</dt>"), "{html}");
        assert!(html.contains("<div><dt>Long</dt>"), "{html}");
        assert_eq!(
            one(Block::List {
                rows: vec![Row {
                    title: Line::from(o("Plants")),
                    sub: Some(Line::from("Daily")),
                    actions: vec![],
                    more: vec![],
                    id: None,
                }],
                more: 2,
            }),
            "<div class=list><div class=item><div class=main><b><bdi dir=auto>Plants</bdi></b>\
<small>Daily</small></div></div></div><p class=more>And 2 more</p>"
        );
        // A row's less-used actions sit behind its own "More", the same
        // disclosure as `Block::Details`, keyed by the row.
        let more = Icon::ExpandMore.html();
        assert_eq!(
            one(Block::List {
                rows: vec![Row {
                    title: Line::from("Ferry"),
                    sub: None,
                    actions: vec![post("pause", "Pause", Style::Small)],
                    more: vec![post("extend", "Extend", Style::Small)],
                    id: RowId::new("s1"),
                }],
                more: 0,
            }),
            format!(
                "<div class=list><div class=item data-id=s1><div class=main><b>Ferry</b></div>\
<div class=acts><button type=button data-act=pause data-path=act class=sm>Pause</button>\
<details data-k=more-s1><summary>More{more}</summary><div class=more-in><div class=acts>\
<button type=button data-act=extend data-path=act class=sm>Extend</button></div></div>\
</details></div></div></div>"
            )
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
        // A job's steps: the mark is a class of the style's own, and a
        // title, what it is for and what is under it are lines.
        assert_eq!(
            one(Block::Track(vec![
                Stage {
                    mark: Mark::Proven,
                    title: Line::from(o("Find <b>flights</b>")),
                    about: Some(Line::from(o("Two options"))),
                    under: Some(Line::from("2 reads brought back something new")),
                },
                Stage {
                    mark: Mark::Running,
                    title: Line::from("Final Review"),
                    about: None,
                    under: None,
                },
            ])),
            format!(
                "<ol class=track><li class=proven><span class=m></span><details data-k=step-0><summary>\
<b><bdi dir=auto>Find &lt;b&gt;flights&lt;/b&gt;</bdi></b>{}</summary><div class=more-in>\
<p><bdi dir=auto>Two options</bdi></p><p>2 reads brought back something new</p></div></details></li>\
<li class=running><span class=m></span><b>Final Review</b></li></ol>",
                super::super::icon::Icon::ExpandMore.html()
            )
        );
        // The same steps as a fact's value: a plan put to the person,
        // drawn as the job will be.
        assert_eq!(
            one(Block::Fields(vec![Fact::new(
                "The plan",
                Value::Track(vec![Stage {
                    mark: Mark::Open,
                    title: Line::from(o("Find <b>flights</b>")),
                    about: Some(Line::from(o("Two options"))),
                    under: None,
                }])
            )])),
            "<dl class=fields><div><dt>The plan</dt><dd><ol class=track><li class=open><span class=m></span>\
<b><bdi dir=auto>Find &lt;b&gt;flights&lt;/b&gt;</bdi></b><p><bdi dir=auto>Two options</bdi></p></li></ol></dd></div></dl>"
        );
        for m in [
            Mark::Open,
            Mark::Running,
            Mark::Proven,
            Mark::Stuck,
            Mark::Skipped,
            Mark::Waiting,
        ] {
            let rule = format!(".track .{}", m.class());
            // Not started and waiting are both the notch.
            let notch = matches!(m, Mark::Open | Mark::Waiting);
            assert!(notch || STYLE.contains(&rule), "no {rule}");
        }
        // The arc turns by the style alone, and is still for a person
        // who asked for less motion (specs/093 FR-050).
        assert!(STYLE.contains("@keyframes turn{to{transform:rotate(1turn)}}"));
        assert!(STYLE.contains(
            "@media (prefers-reduced-motion:reduce){.track .running .m{animation:none}}"
        ));
        let more = Icon::ExpandMore.html();
        assert_eq!(
            one(Block::Details {
                key: "activity",
                summary: "Activity".into(),
                open: true,
                blocks: vec![Block::Note(Line::from("None yet"))],
            }),
            format!(
                "<details data-k=activity open><summary>Activity{more}</summary>\
<div class=more-in><p class=note>None yet</p></div></details>"
            )
        );
        assert_eq!(
            one(Block::Details {
                key: "k",
                summary: "S".into(),
                open: false,
                blocks: vec![],
            }),
            format!(
                "<details data-k=k><summary>S{more}</summary><div class=more-in></div></details>"
            )
        );
        assert_eq!(
            one(Block::Code("sesh credential request docs".into())),
            "<pre class=code><code>sesh credential request docs</code></pre>"
        );
        // With no clock, a time is whole and in UTC.
        assert_eq!(
            one(Block::Time(Time::new(AT, TimeStyle::DateTime))),
            "<p class=note><time datetime=2026-01-15T09:00:00Z data-at=2026-01-15T09:00:00Z \
data-style=datetime>15 January 2026 at 09:00 UTC</time></p>"
        );
        assert_eq!(
            one(Block::Day(Time::new(AT, TimeStyle::Date))),
            "<h2 class=day><time datetime=2026-01-15T09:00:00Z data-at=2026-01-15T09:00:00Z \
data-style=day>Thursday 15 January 2026</time></h2>"
        );
        assert_eq!(
            one(Block::Live),
            "<div class=live><img id=live alt=\"\"><span id=pointer class=pointer hidden></span></div>"
        );
        // An approval's call: under the gateway's label, or an argument it
        // doesn't declare under its raw name, as code; every value whole.
        let rows = vec![
            CallRow {
                label: CallLabel::Ours("Site".into()),
                value: vec![
                    Outside::whole("x.org", sesh_core::FieldKind::Address),
                    Outside::whole("<b.x.org>", sesh_core::FieldKind::Address),
                ],
            },
            CallRow {
                label: CallLabel::Theirs(o("Site</dt>")),
                value: vec![Outside::whole("x", sesh_core::FieldKind::Other)],
            },
        ];
        let call = one(Block::Call(rows));
        assert_eq!(
            call,
            "<dl class=call><div><dt>Site</dt><dd><bdi dir=auto>x.org</bdi><br>\
<bdi dir=auto>&lt;b.x.org&gt;</bdi></dd></div><div><dt><code><bdi dir=auto>Site&lt;/dt&gt;</bdi></code></dt>\
<dd><bdi dir=auto>x</bdi></dd></div></dl>"
        );
        assert!(!call.contains("another argument"));
        check(&call).unwrap();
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
            "<div class=form><div class=one><p class=label>Post results in</p>\
<label class=opt><input type=radio name=c0 value=o0 checked> <span>This chat</span></label>\
<label class=opt><input type=radio name=c0 value=o1> <span>With <bdi dir=auto>&lt;b&gt;max</bdi></span></label></div>\
<label class=check><input type=checkbox name=c1> <span>Loud</span></label></div>"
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
        // Steps past four are in a box that scrolls, said above it
        // (specs/101).
        let stage = || Stage {
            mark: Mark::Open,
            title: Line::from("S"),
            about: None,
            under: None,
        };
        let four = one(Block::Track((0..4).map(|_| stage()).collect()));
        assert!(four.starts_with("<ol class=track>"), "{four}");
        let five = one(Block::Track((0..5).map(|_| stage()).collect()));
        assert!(
            five.starts_with(
                "<p class=hint>5 steps: the list scrolls.</p><ol class=\"track long\">"
            ),
            "{five}"
        );
        // A finished step is its title; what it was for and what proved
        // it open under it (specs/101 FR-007).
        let done = one(Block::Track(vec![
            Stage {
                mark: Mark::Proven,
                title: Line::from("Look"),
                about: Some(Line::from("For")),
                under: Some(Line::from("Proven")),
            },
            Stage {
                mark: Mark::Proven,
                title: Line::from("Bare"),
                about: None,
                under: None,
            },
            Stage {
                mark: Mark::Running,
                title: Line::from("Now"),
                about: Some(Line::from("For")),
                under: None,
            },
        ]));
        assert_eq!(
            done,
            format!(
                "<ol class=track><li class=proven><span class=m></span><details data-k=step-0>\
<summary><b>Look</b>{}</summary><div class=more-in><p>For</p><p>Proven</p></div></details></li>\
<li class=proven><span class=m></span><b>Bare</b></li>\
<li class=running><span class=m></span><b>Now</b><p>For</p></li></ol>",
                super::super::icon::Icon::ExpandMore.html()
            )
        );
        // Finished steps are a line each: they don't make a box.
        let finished = || Stage {
            mark: Mark::Proven,
            title: Line::from("S"),
            about: Some(Line::from("A")),
            under: None,
        };
        let six = one(Block::Track(
            (0..6).map(|_| finished()).chain([stage()]).collect(),
        ));
        assert!(six.starts_with("<ol class=track>"), "{six}");
        // What can run long scrolls in its own box (specs/101).
        assert_eq!(
            one(Block::Scroll(vec![Block::Note(Line::from("A"))])),
            "<div class=scroll><p class=note>A</p></div>"
        );
        // A decision is set apart; its expiry says how long is left, on
        // the card's top line, beside who asks (specs/101).
        let clock = Clock::new(AT, None, sesh_core::Dates::Dmy);
        let decide = || Block::Buttons {
            actions: vec![post("approve", "Approve", Style::Main)],
            expires: Some(Time::new(AT + 900, TimeStyle::DateTime)),
        };
        assert_eq!(
            block(&decide(), Some(&clock)),
            "<div class=\"row decide\"><button type=button data-act=approve data-path=act>Approve</button></div>"
        );
        let mut c = Card::new(super::super::icon::Icon::Key, Words::new("Approval"))
            .by(Line::from("Robin asks"))
            .with(decide());
        c.clock = Some(clock);
        assert!(
            card(&c).contains(
                "<span class=by>Robin asks</span><span class=by>Expires <time datetime=2026-01-15T09:15:00Z \
data-at=2026-01-15T09:15:00Z data-style=relative>in 15 minutes</time></span></p>"
            ),
            "{}",
            card(&c)
        );
        assert_eq!(
            one(Block::Buttons {
                actions: vec![post("keep", "Keep", Style::Alt)],
                expires: None,
            }),
            "<div class=\"row\"><button type=button data-act=keep data-path=act class=alt>Keep</button></div>"
        );
    }

    #[test]
    fn a_long_quote_says_it_is_long() {
        // specs/071 (threat model F20): a value longer than its box shows
        // whole says so, in the gateway's words, above it.
        let warn = "<p class=warn>";
        let short = "a line\n".repeat(20);
        assert!(!one(Block::Quote(Outside::lines(&short, 5000))).contains(warn));
        let lines = "a line\n".repeat(21);
        let html = one(Block::Quote(Outside::lines(&lines, 5000)));
        assert!(html.starts_with(warn), "{html}");
        assert!(html.contains("147 characters on 21 lines"), "{html}");
        let wide = "x".repeat(1001);
        let html = one(Block::Fields(vec![Fact::new(
            "Asked",
            Value::Quote(Outside::lines(&wide, 5000)),
        )]));
        assert!(html.contains("1001 characters on 1 line"), "{html}");
        // The warning comes first; only a box said to scroll is the
        // shorter one (specs/101).
        assert!(
            html.find(warn) < html.find("<div class=\"quote long\">"),
            "the warning comes first: {html}"
        );
        assert!(!html.contains("<div class=quote>"), "{html}");
        let html = one(Block::Quote(Outside::lines(&"x".repeat(1000), 5000)));
        assert!(!html.contains(warn), "{html}");
    }

    fn a_forecast(place: Option<&str>) -> Forecast {
        Forecast {
            place: place.map(|p| Outside::new(p, 200)),
            now: Some(72),
            icon: Icon::ClearDay,
            said: Line::from("Clear · H 75° · L 58°"),
            facts: vec![Words::new("Feels like 73°"), Words::new("Wind 6 mph")],
            hours_title: Words::new("Hourly forecast"),
            hours: vec![
                Hour {
                    at: Words::new("Now"),
                    icon: Icon::ClearDay,
                    wet: None,
                    degrees: Some(72),
                },
                Hour {
                    at: Words::new("14"),
                    icon: Icon::Rainy,
                    wet: Some(60),
                    degrees: None,
                },
            ],
            days_title: Words::new("3-day forecast"),
            days: vec![
                Ahead {
                    day: Words::new("Today"),
                    icon: Icon::ClearDay,
                    wet: None,
                    low: 58,
                    high: 75,
                },
                Ahead {
                    day: Words::new("Saturday"),
                    icon: Icon::Rainy,
                    wet: Some(250),
                    low: 50,
                    high: 90,
                },
            ],
            source: Line::from("Weather data by Open-Meteo.com"),
        }
    }

    #[test]
    fn a_forecast_draws_its_numbers_its_bars_and_its_place_as_outside_text() {
        // specs/097 FR-005 (plan D1, D2): typed numbers, the gateway's
        // words, closed icons; the place through the one escape; each
        // bar's ends as classes on the span of every day (50 to 90),
        // today's dot where it is now; no style attribute anywhere.
        let html = one(Block::Forecast(a_forecast(Some("Lisbon <b>"))));
        check(&html).unwrap();
        assert!(
            html.starts_with(
                "<div class=fc><p class=place><bdi dir=auto>Lisbon &lt;b&gt;</bdi></p>"
            ),
            "{html}"
        );
        assert!(
            html.contains(&format!(
                "<div class=now><p class=deg>72°</p>{}</div><p class=said>Clear · H 75° · L 58°</p>\
<p class=facts>Feels like 73° · Wind 6 mph</p><h2>Hourly forecast</h2><ol class=hours>",
                Icon::ClearDay.html()
            )),
            "{html}"
        );
        assert!(html.contains(&format!(
            "<li><small>14</small><span class=g>{}<small class=wet>60%</small></span><b></b></li>",
            Icon::Rainy.html()
        )), "{html}");
        // Today: 58 to 75 of 50 to 90 is 4 to 13 twentieths (rounded),
        // now (72) at 11; Saturday the whole track, its chance capped.
        assert!(html.contains("<span class=bar aria-hidden=true><span class=\"f4 t13\"></span><span class=\"dot f11\"></span></span>"), "{html}");
        assert!(
            html.contains("<span class=\"f0 t20\"></span></span>"),
            "{html}"
        );
        assert!(html.contains("<small class=wet>100%</small>"), "{html}");
        assert!(
            html.ends_with("<p class=src>Weather data by Open-Meteo.com</p></div>"),
            "{html}"
        );
        assert!(!html.contains("style="));
        // By coordinates there is no place; a hostile one is text.
        let none = one(Block::Forecast(a_forecast(None)));
        assert!(none.starts_with("<div class=fc><div class=now>"), "{none}");
        for h in crate::cards::model::hostile_texts() {
            let html = one(Block::Forecast(a_forecast(Some(&h))));
            check(&html).unwrap();
        }
    }

    fn a_route(to: &str, road: &str) -> Route {
        Route {
            to: Outside::new(to, 200),
            under: Line::from(Outside::new("120 Oak Ave", 200))
                .then(" · from ")
                .then(Outside::new("418 Elm St", 200)),
            minutes: 14,
            icon: Icon::DirectionsCar,
            said: Line::from("4.2 mi · Driving"),
            quiet: Some(Line::from("No live traffic")),
            // Two points north, then two east.
            line: vec![(10.0, 59.0), (10.0, 59.01), (10.02, 59.01)],
            dotted: false,
            steps_title: Words::new("2 steps"),
            steps: vec![
                Turn {
                    icon: Icon::Straight,
                    said: Line::from("Head north on ").then(Outside::new(road, 200)),
                    far: Some(Words::new("0.9 mi")),
                },
                Turn {
                    icon: Icon::Flag,
                    said: Line::from("Arrive"),
                    far: None,
                },
            ],
            open: false,
        }
    }

    #[test]
    fn a_route_draws_its_places_its_minutes_its_line_and_its_steps() {
        // specs/098 FR-008 (plan D9): the places through the one escape,
        // the minutes large, the line as an SVG of numbers alone with a
        // ring where it starts and a dot where it ends, its numbers again
        // for the map's script, the steps under a fold; no style
        // attribute, no address, no link.
        let html = one(Block::Route(a_route("Riverside Library <b>", "Elm St")));
        check(&html).unwrap();
        assert!(
            html.starts_with(
                "<div class=rt><p class=to><bdi dir=auto>Riverside Library &lt;b&gt;</bdi></p>\
<p class=under><bdi dir=auto>120 Oak Ave</bdi> · from <bdi dir=auto>418 Elm St</bdi></p>"
            ),
            "{html}"
        );
        assert!(
            html.contains(&format!(
                "<div class=now><p class=dur><b>14</b> min</p>{}</div>\
<p class=said>4.2 mi · Driving</p><p class=quiet>No live traffic</p>",
                Icon::DirectionsCar.html()
            )),
            "{html}"
        );
        // The map's box: the line's numbers for the script, and the
        // plain line, fitted to 320 by 180 with a margin.
        assert!(
            html.contains(
                "<div class=map data-line=\"10.00000,59.00000 10.00000,59.01000 10.02000,59.01000\">\
<svg viewBox=\"0 0 320 180\" aria-hidden=true><polyline class=ln points=\""
            ),
            "{html}"
        );
        assert!(html.contains("<circle class=a cx="), "{html}");
        assert!(html.contains("<circle class=b cx="), "{html}");
        assert!(!html.contains("data-walk"), "{html}");
        assert!(
            html.contains(&format!(
                "<details data-k=steps><summary>2 steps{}</summary><div class=more-in><ol class=turns>\
<li>{}<span>Head north on <bdi dir=auto>Elm St</bdi></span><small>0.9 mi</small></li>\
<li>{}<span>Arrive</span></li></ol></div></details></div>",
                Icon::ExpandMore.html(),
                Icon::Straight.html(),
                Icon::Flag.html()
            )),
            "{html}"
        );
        for bad in ["style=", "href", "src=", "http", "<a"] {
            assert!(!html.contains(bad), "{bad}: {html}");
        }
        // Past an hour, hours and minutes; on foot, dotted; no steps, no
        // fold; open, open.
        let mut r = a_route("Library", "Elm St");
        r.minutes = 85;
        r.dotted = true;
        r.quiet = None;
        r.open = true;
        let html = one(Block::Route(r));
        assert!(
            html.contains("<p class=dur><b>1</b> h <b>25</b> min</p>"),
            "{html}"
        );
        assert!(html.contains(" data-walk>"), "{html}");
        assert!(
            html.contains("<svg viewBox=\"0 0 320 180\" aria-hidden=true class=walk>"),
            "{html}"
        );
        assert!(html.contains("<details data-k=steps open>"), "{html}");
        assert!(!html.contains("quiet"), "{html}");
        let mut r = a_route("Library", "Elm St");
        r.minutes = 120;
        r.steps.clear();
        let html = one(Block::Route(r));
        assert!(html.contains("<p class=dur><b>2</b> h</p>"), "{html}");
        assert!(!html.contains("<details"), "{html}");
        // Hostile places and roads are text.
        for h in crate::cards::model::hostile_texts() {
            check(&one(Block::Route(a_route(&h, &h)))).unwrap();
        }
    }

    #[test]
    fn a_routes_line_fits_its_box_and_keeps_its_shape() {
        // plan D9: Web Mercator into 320 by 180 less a margin of 16, its
        // longer side filling the box and the other centred; one point,
        // or none, in the middle.
        let pts = fit(&[(10.0, 59.0), (10.0, 59.01), (10.02, 59.01)]);
        let (xs, ys): (Vec<f64>, Vec<f64>) = pts.iter().copied().unzip();
        let (x0, x1) = (
            xs.iter().cloned().fold(f64::MAX, f64::min),
            xs.iter().cloned().fold(f64::MIN, f64::max),
        );
        let (y0, y1) = (
            ys.iter().cloned().fold(f64::MAX, f64::min),
            ys.iter().cloned().fold(f64::MIN, f64::max),
        );
        assert!(x0 >= 16.0 - 1e-9 && x1 <= 304.0 + 1e-9, "{pts:?}");
        assert!(y0 >= 16.0 - 1e-9 && y1 <= 164.0 + 1e-9, "{pts:?}");
        // North is up: the start is below the second point.
        assert!(pts[0].1 > pts[1].1, "{pts:?}");
        // One side fills its span.
        assert!(
            (x1 - x0 - 288.0).abs() < 1e-6 || (y1 - y0 - 148.0).abs() < 1e-6,
            "{pts:?}"
        );
        assert_eq!(fit(&[(5.0, 5.0)]), vec![(160.0, 90.0)]);
        assert!(fit(&[]).is_empty());
    }

    #[test]
    fn a_forecasts_days_with_one_temperature_still_show_a_mark() {
        // specs/097 edge cases: every day the same, and a day whose low
        // is its high.
        let mut f = a_forecast(None);
        for d in &mut f.days {
            d.low = 10;
            d.high = 10;
        }
        let html = one(Block::Forecast(f));
        assert_eq!(html.matches("<span class=\"f0 t20\">").count(), 2, "{html}");
        let mut f = a_forecast(None);
        f.days[0].low = 90;
        f.days[0].high = 90;
        f.now = None;
        let html = one(Block::Forecast(f));
        assert!(html.contains("<span class=\"f19 t20\">"), "{html}");
        assert!(!html.contains("dot"), "{html}");
        assert_eq!(twentieth(5, 0, 10), 10);
        assert_eq!(twentieth(-5, 0, 10), 0);
        assert_eq!(twentieth(15, 0, 10), 20);
    }

    #[test]
    fn things_are_drawn_as_what_they_are() {
        // A file: its type's icon, its name, its type and size; gone, it
        // says so. Never its reference.
        let file = one(Block::Fields(vec![Fact::new(
            "File",
            Value::File(FileView {
                name: Some(Outside::new("quote.pdf", 100)),
                kind: FileType::of("application/pdf", "quote.pdf"),
                size: Some(182_400),
            }),
        )]));
        assert_eq!(
            file,
            "<dl class=fields><div class=in><dt>File</dt><dd><div class=thing><span class=tile>\
<span class=\"ico ico-picture_as_pdf\" aria-hidden=true></span></span><div class=main>\
<b><bdi dir=auto>quote.pdf</bdi></b><small>PDF · 182 KB</small></div></div></dd></div></dl>"
        );
        let gone = one(Block::Fields(vec![Fact::bare(Value::File(FileView {
            name: None,
            kind: FileType::Other,
            size: None,
        }))]));
        assert!(
            gone.contains("A file") && gone.contains("No longer available"),
            "{gone}"
        );
        for (mime, name, kind) in [
            ("image/png", "x", FileType::Image),
            ("", "receipts.xlsx", FileType::Sheet),
            ("text/csv", "x", FileType::Sheet),
            ("application/octet-stream", "notes.docx", FileType::Document),
            ("", "x.bin", FileType::Other),
            ("", "noext", FileType::Other),
        ] {
            assert_eq!(FileType::of(mime, name), kind, "{mime} {name}");
        }
        // A site: its validated host first, the whole address under it.
        let site = |s: &str| {
            one(Block::Fields(vec![Fact::bare(Value::Site(SiteView::of(
                s,
            )))]))
        };
        let feed = site("https://news.example/feed.xml");
        assert!(
            feed.contains("<b>news.example</b><small><bdi dir=auto>https://news.example/feed.xml</bdi></small>"),
            "{feed}"
        );
        assert!(site("shop.example").contains("<b>shop.example</b></div>"));
        // A look-alike host is never the gateway's: the address alone,
        // every non-ASCII character flagged.
        let fake = site("p\u{0430}ypal.example");
        assert!(
            fake.contains("<mark class=na>") && !fake.contains("<small>"),
            "{fake}"
        );
        // A schedule: its name and when it runs, in words.
        let sched = one(Block::Fields(vec![Fact::bare(Value::Schedule(
            ScheduleView {
                name: Some(Outside::new("Market", 100)),
                when: Line::from(Words::fill("Fridays at {}", vec![Slot::Clock(7, 30)])),
            },
        ))]));
        assert!(
            sched.contains("ico-event_repeat")
                && sched
                    .contains("<b><bdi dir=auto>Market</bdi></b><small>Fridays at 07:30</small>"),
            "{sched}"
        );
        for h in [file, gone, feed, fake, sched] {
            check(&h).unwrap();
        }
    }

    #[test]
    fn a_card_reads_its_times_against_its_clock_and_says_who_it_is_from() {
        let oslo = Clock::new(
            AT,
            jiff::tz::TimeZone::get("Europe/Oslo").ok(),
            sesh_core::Dates::Dmy,
        );
        let c = Card::new(Icon::VerifiedUser, "Approval")
            .by(Line::from(Outside::new("Robin", 100)).then(" asks"))
            .at(oslo)
            .with(Block::Note(Line::from(Words::fill(
                "Next run {}",
                vec![Slot::Time(Time::new(
                    AT + 22 * 3600 - 1800,
                    TimeStyle::DateTime,
                ))],
            ))));
        let html = card(&c);
        assert!(
            html.starts_with(
                "<div id=card><p class=who><span class=\"ico ico-verified_user\" aria-hidden=true></span>\
Approval<span class=by><bdi dir=auto>Robin</bdi> asks</span></p>"
            ),
            "{html}"
        );
        assert!(
            html.contains(
                "<time datetime=2026-01-16T07:30:00+01:00 data-at=2026-01-16T06:30:00Z \
data-zone=Europe/Oslo data-style=datetime>tomorrow at 06:30 UTC</time>"
            ),
            "the browser says it in its own zone; the moment names the person's (specs/124): {html}"
        );
        check(&html).unwrap();
        // The live view's status line sits right under its picture.
        let live = card(
            &Card::new(Icon::Language, "Browser")
                .with(Block::Live)
                .with(Block::Note(Line::from("Open it."))),
        );
        assert!(
            live.contains("<div class=live><img id=live alt=\"\"><span id=pointer class=pointer hidden></span></div><p id=result role=status></p><p class=note>"),
            "{live}"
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
                    to: "/credential-card/",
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
                    to: "/memory-card/",
                },
            }),
            "<button type=button data-act=show data-replace=/memory-card/>Show</button>"
        );
        // An outside address is opened by a button the core answers,
        // never a link: where the card is (specs/090), or always in a
        // tab of its own (specs/096 FR-006). No address is in the page.
        for (target, attr) in [
            (Target::Out, "data-out"),
            (Target::Beside, "data-out=beside"),
        ] {
            let html = action(&Action {
                verb: "make",
                label: "Open the setup page".into(),
                style: Style::Alt,
                target,
            });
            assert_eq!(
                html,
                format!(
                    "<button type=button data-act=make {attr} data-path=act class=alt>Open the setup page</button>"
                )
            );
            check(&html).unwrap();
        }
    }

    #[test]
    fn a_row_carries_its_id_and_a_card_its_polling() {
        let r = Row {
            title: Line::from("shop.example"),
            sub: None,
            actions: vec![post("forget", "Forget", Style::Small)],
            more: vec![],
            id: RowId::new("shop.example"),
        };
        assert_eq!(
            row(&r, None),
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
            card(&Card::new(Icon::Psychology, "Memory").touch()),
            "<div id=card class=touch><p class=who><span class=\"ico ico-psychology\" aria-hidden=true></span>\
Memory</p><p id=result role=status></p></div>"
        );
        assert_eq!(
            card(&Card::new(Icon::VerifiedUser, "Approval").poll(3)),
            "<div id=card data-poll=3><p class=who><span class=\"ico ico-verified_user\" aria-hidden=true></span>\
Approval</p><p id=result role=status></p></div>"
        );
        assert_eq!(
            card(
                &Card::new(Icon::Psychology, "Memory")
                    .with(Block::Heading(Line::from("Your memories")))
            ),
            "<div id=card><p class=who><span class=\"ico ico-psychology\" aria-hidden=true></span>Memory</p>\
<h1>Your memories</h1><p id=result role=status></p></div>"
        );
    }

    #[test]
    fn a_card_shows_its_icon_before_its_label_and_nothing_else() {
        for i in Icon::ALL {
            let html = card(&Card::new(i, "Label"));
            assert!(
                html.starts_with(&format!("<div id=card><p class=who>{}Label</p>", i.html())),
                "{html}"
            );
            assert_eq!(html.matches("<span").count(), 1, "{html}");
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
        for h in super::super::hostile_texts() {
            let html = card(&super::super::hostile_card(&h));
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
