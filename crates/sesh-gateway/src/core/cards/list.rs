//! A job's list's card (specs/100, ADR 0098): the core's answer to every
//! change a job's `do` step listed in one sitting, drawn as the proposal's
//! sketch has it:
//!
//! - the kind line, "Approval · Robin asks", and "Make these 238
//!   changes?";
//! - the job's steps in the tracker's circles and lines, with the step
//!   that listed them proven, "Your approval" turning, "Make the changes"
//!   and the rest of the job still open;
//! - what changes, counted by kind, a kind fewer rows make marked to look
//!   at first;
//! - every row on one line, ticked, in a box that scrolls: what it is,
//!   and under it what it holds now and what it becomes; the rows a kind
//!   fewer rows make come first. A row whose "now" couldn't be read
//!   starts unticked, and says so;
//! - "Approve 237 changes", its count following the ticks, and "Not now".
//!   No standing rule.
//!
//! Every word is the core's or the declaration's `Words`; everything the
//! agent sent and every value read is `Outside`.

use super::ask::{Settled, Who, button};
use super::model::icon::Icon;
use super::model::words::{Line, Outside, Slot, Time, TimeStyle, Words};
use super::model::{Block, Card, Mark, Stage, Style, Tally, Tick};
use crate::core::declare::{Listing, Now};
use serde_json::Value;

const LABEL: Words = Words::new("Approval");

const UNREAD: Words = Words::new("What this changes now couldn't be read, so it starts unticked.");

const FEWER: Words = Words::new("fewer than most: look at these first");

/// The name the rows' boxes share, which the yes sends.
pub(in crate::core) const ROWS: &str = "rows";

/// The most of one value a row's line shows.
const VALUE_MAX: usize = 120;

/// One row as the card draws it.
#[derive(Clone, Debug)]
pub(in crate::core) struct RowView {
    pub place: u32,
    pub args: Value,
    /// What it changes now, as read when the list was closed.
    pub now: Option<Now>,
}

/// Everything a list's card is drawn from.
pub(in crate::core) struct ListView<'a> {
    pub listing: &'a Listing,
    pub icon: Icon,
    pub who: Who,
    pub rows: Vec<RowView>,
    pub expires_at: i64,
    pub state: Settled,
    /// The job's steps (each title, outside text, and whether proven)
    /// and the one it is at; empty when they couldn't be read.
    pub stages: Vec<(String, bool)>,
    pub at: usize,
}

/// A kept "now", as the kernel stores it.
pub(in crate::core) fn now_of(v: Option<&Value>) -> Option<Now> {
    let v = v?;
    Some(Now {
        title: v["title"].as_str().unwrap_or_default().to_string(),
        fields: v["fields"]
            .as_array()?
            .iter()
            .filter_map(|p| {
                Some((
                    p.get(0)?.as_str()?.to_string(),
                    p.get(1)?.as_str()?.to_string(),
                ))
            })
            .collect(),
    })
}

/// An argument's value as one line of text.
fn text_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Array(xs) => Some(
            xs.iter()
                .map(|x| {
                    x.as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| x.to_string())
                })
                .collect::<Vec<_>>()
                .join(", "),
        ),
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

/// The listing's fields this row's arguments give, in the listing's order.
fn changed<'l>(l: &'l Listing, args: &Value) -> Vec<&'l (&'static str, Words)> {
    l.fields
        .iter()
        .filter(|(arg, _)| args.get(arg).is_some_and(|v| !v.is_null()))
        .collect()
}

/// The quiet line under a row: what each field holds now and what it
/// becomes; for a new thing, what it is given beyond its name.
fn line_of(l: &Listing, r: &RowView) -> Option<Line> {
    let mut line: Option<Line> = None;
    let title = r.now.as_ref().map(|n| n.title.as_str()).unwrap_or_default();
    for (arg, _) in changed(l, &r.args) {
        let Some(new) = r.args.get(arg).and_then(text_of) else {
            continue;
        };
        let part = if l.new.is_some() {
            // A new thing's name is its title already.
            if !title.is_empty() && title.contains(new.as_str()) {
                continue;
            }
            Line::from(Outside::new(&new, VALUE_MAX))
        } else {
            let old = r
                .now
                .as_ref()
                .and_then(|n| n.fields.iter().find(|(a, _)| a == arg))
                .map(|(_, v)| v.clone())
                .unwrap_or_default();
            if old.is_empty() {
                Line::from("none → ").then(Outside::new(&new, VALUE_MAX))
            } else {
                Line::from(Outside::new(&old, VALUE_MAX))
                    .then(" → ")
                    .then(Outside::new(&new, VALUE_MAX))
            }
        };
        line = Some(match line {
            Some(l) => l.then(" · ").and(part),
            None => part,
        });
    }
    line
}

/// What changes, by kind, and which kinds fewer rows make.
fn tally(l: &Listing, rows: &[RowView]) -> (Vec<Tally>, Vec<&'static str>) {
    let n = rows.len() as i64;
    if let Some(new) = &l.new {
        return (
            vec![Tally {
                label: Line::from(new.clone()),
                count: n,
                note: None,
            }],
            vec![],
        );
    }
    let mut out = vec![];
    let mut fewer = vec![];
    for (arg, label) in l.fields {
        let count = rows
            .iter()
            .filter(|r| r.args.get(arg).is_some_and(|v| !v.is_null()))
            .count() as i64;
        if count == 0 {
            continue;
        }
        let few = n >= 4 && count * 2 < n;
        if few {
            fewer.push(*arg);
        }
        out.push(Tally {
            label: Line::from(label.clone()),
            count,
            note: few.then_some(FEWER),
        });
    }
    // The kinds to look at first come first.
    out.sort_by_key(|t| t.note.is_none());
    (out, fewer)
}

fn tick(l: &Listing, r: &RowView) -> Tick {
    let title = match r.now.as_ref().map(|n| n.title.as_str()) {
        Some(t) if !t.is_empty() => Line::from(Outside::new(t, VALUE_MAX)),
        _ => Line::from(Words::fill(
            "Change {}",
            vec![Slot::Num(i64::from(r.place))],
        )),
    };
    Tick {
        value: r.place,
        checked: r.now.is_some(),
        title,
        line: line_of(l, r),
        note: r.now.is_none().then_some(UNREAD),
    }
}

/// The tracker: the job's steps, with the list's approval and making in
/// place after the step that listed it.
fn track(v: &ListView<'_>) -> Vec<Stage> {
    let n = v.rows.len() as i64;
    let mut out = vec![];
    let listed = Words::fill("Listed {} changes", vec![Slot::Num(n)]);
    if v.stages.is_empty() {
        out.push(Stage {
            mark: Mark::Proven,
            title: Line::from("Your job's step"),
            about: None,
            under: Some(Line::from(listed.clone())),
        });
    }
    for (i, (title, proven)) in v.stages.iter().enumerate() {
        let title = Line::from(Outside::new(title, 60));
        if i == v.at {
            out.push(Stage {
                mark: Mark::Proven,
                title,
                about: None,
                under: Some(Line::from(listed.clone())),
            });
            break;
        }
        out.push(Stage {
            mark: if *proven { Mark::Proven } else { Mark::Open },
            title,
            about: None,
            under: None,
        });
    }
    out.push(Stage {
        mark: Mark::Running,
        title: Line::from("Your approval"),
        about: None,
        under: Some(Line::from(Words::fill("{} changes", vec![Slot::Num(n)]))),
    });
    out.push(Stage {
        mark: Mark::Open,
        title: Line::from("Make the changes"),
        about: None,
        under: None,
    });
    for (title, _) in v.stages.iter().skip(v.at + 1) {
        out.push(Stage {
            mark: Mark::Open,
            title: Line::from(Outside::new(title, 60)),
            about: None,
            under: None,
        });
    }
    out
}

pub(in crate::core) fn draw(v: &ListView<'_>) -> Card {
    let asker = match &v.who {
        Who::Agent { shown, .. } => Line::from(Outside::new(shown, 100)),
        Who::Gone(id) => Line::from("Agent ").then(Outside::new(id, 100)),
    };
    let n = v.rows.len() as i64;
    let question = Words::fill("Make these {} changes?", vec![Slot::Num(n)]);
    let card = Card::new(v.icon, LABEL);
    let said = match v.state {
        Settled::Pending => None,
        Settled::Done | Settled::Approved => Some((
            Icon::CheckCircle,
            "You approved this list. Only the ticked changes were made.",
        )),
        Settled::Declined => Some((Icon::Cancel, "You said not now. Nothing was made.")),
        Settled::Expired => Some((Icon::Schedule, "This list expired unanswered.")),
    };
    if let Some((icon, said)) = said {
        return card
            .by(asker.then(" asked"))
            .with(Block::Heading(Line::from(Words::new(
                "Make these changes?",
            ))))
            .with(Block::State {
                icon,
                said: Line::from(said),
            });
    }
    let (tally, fewer) = tally(v.listing, &v.rows);
    let mut rows: Vec<&RowView> = v.rows.iter().collect();
    // The rows a kind fewer rows make come first; then the list's order.
    rows.sort_by_key(|r| {
        !fewer
            .iter()
            .any(|a| r.args.get(a).is_some_and(|x| !x.is_null()))
    });
    let ticked = v.rows.iter().filter(|r| r.now.is_some()).count() as i64;
    let mut card = card
        .by(asker.then(" asks"))
        .with(Block::Heading(Line::from(question)))
        .with(Block::Track(track(v)));
    if v.rows.iter().any(|r| r.now.is_none()) {
        card = card.with(Block::Warn(Words::new(
            "What some of these change now couldn't be read; those start unticked.",
        )));
    }
    card.with(Block::Ticks {
        name: ROWS,
        heading: Words::new("What changes"),
        tally,
        rows: rows.into_iter().map(|r| tick(v.listing, r)).collect(),
    })
    .with(Block::Buttons {
        actions: vec![
            button(
                "yes",
                Words::fill("Approve {} changes", vec![Slot::Ticked(ROWS, ticked)]),
                Style::Main,
                &[ROWS],
            ),
            button("no", Words::new("Not now"), Style::Alt, &[]),
        ],
        expires: Some(Time::new(v.expires_at, TimeStyle::Relative)),
    })
}

#[cfg(test)]
mod tests {
    use super::super::{Texts, sample_list};
    use crate::core::testing::probe::PROBE;

    fn contacts(action: &str) -> &'static crate::core::declare::Action {
        crate::features::google_contacts::GOOGLE_CONTACTS
            .actions
            .iter()
            .find(|a| a.id == action)
            .unwrap()
    }

    #[test]
    fn the_card_is_the_sketch_tracker_kinds_rows_and_a_counted_yes() {
        // specs/100 FR-005
        let card = sample_list(
            &crate::features::google_contacts::GOOGLE_CONTACTS,
            contacts("change"),
            &Texts::Plain,
        )
        .unwrap();
        let html = super::super::model::render::card(&card);
        assert!(html.contains("Make these 6 changes?"), "{html}");
        assert!(html.contains("class=track"), "{html}");
        assert!(html.contains("Your approval") && html.contains("Make the changes"));
        assert!(html.contains("What changes"));
        assert!(html.contains("look at these first"));
        // The mail row, a kind fewer rows make, comes first.
        let mail = html.find("mia@oldwork.example").unwrap();
        let address = html.find("Elvegata 11").unwrap();
        assert!(mail < address);
        assert!(
            html.contains("Elvegata 11, 5003 Skarvik</bdi> → <bdi dir=auto>Fjordveien 40"),
            "{html}"
        );
        assert!(html.contains("name=rows value=1 checked"), "{html}");
        // One unread row starts unticked; the yes counts the ticks.
        assert!(html.contains("starts unticked"));
        assert!(html.contains("<span data-ticked=rows>5</span>"), "{html}");
        assert!(html.contains("Not now"));
        assert!(!html.contains("Always allow"));
    }

    #[test]
    fn a_rows_outside_text_is_escaped_and_never_a_label() {
        // specs/100 FR-005: a hostile title, value and argument.
        let h = "<script>alert(1)</script>";
        for (f, a) in [
            (
                &PROBE,
                PROBE.actions.iter().find(|a| a.id == "drop").unwrap(),
            ),
            (
                &crate::features::google_contacts::GOOGLE_CONTACTS,
                contacts("add"),
            ),
        ] {
            let card = sample_list(f, a, &Texts::Hostile(h)).unwrap();
            let html = super::super::model::render::card(&card);
            assert!(!html.contains(h));
            assert!(html.contains("&lt;script&gt;"));
        }
    }

    #[test]
    fn new_things_are_counted_as_new() {
        let card = sample_list(
            &crate::features::google_contacts::GOOGLE_CONTACTS,
            contacts("add"),
            &Texts::Plain,
        )
        .unwrap();
        let html = super::super::model::render::card(&card);
        assert!(html.contains("New contact"), "{html}");
        assert!(html.contains("Lia Holm"));
    }
}
