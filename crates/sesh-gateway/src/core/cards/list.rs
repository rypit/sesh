//! A job's list's card (specs/100, ADR 0098): the core's answer to every
//! change a job's `do` step listed in one sitting. One ask, one card, every
//! row on it:
//!
//! - the kind line, "Approval · Robin asks", and the question;
//! - the job, and a count;
//! - each row with a tick, started ticked, titled by what it changes as
//!   its feature read it when the list was closed, then what it was and
//!   what it becomes, under the action's own labels. A row whose "before"
//!   couldn't be read starts unticked, and says so;
//! - a yes that sends the ticked rows' numbers, and a no. No standing rule.
//!
//! Every word is the core's or the declaration's `Words`; everything the
//! agent sent and every value read is `Outside`. A stored "before" keeps
//! its label as text: the card shows a label only where it is one of the
//! action's own (the labels its samples declare), never the stored text.

use super::ask::{During, Settled, Who, button, shown_as};
use super::model::icon::Icon;
use super::model::words::{Line, Outside, Slot, Time, TimeStyle, Words};
use super::model::{Block, Card, Fact, Style, Tick};
use crate::core::declare::{Prompt, Shows};
use serde_json::Value;
use sesh_core::FieldKind;

const LABEL: Words = Words::new("Approval");

const QUESTION: Words = Words::new("Make the changes you leave ticked?");

const UNREAD: Words =
    Words::new("What this changes couldn't be read when the list was made, so it starts unticked.");

/// The name the rows' boxes share, which the yes sends.
pub(in crate::core) const ROWS: &str = "rows";

/// One row as the card draws it.
#[derive(Clone, Debug)]
pub(in crate::core) struct RowView {
    pub place: u32,
    pub args: Value,
    /// What it changes, as read when the list was closed: each label's
    /// text and the value.
    pub before: Option<Vec<(String, String)>>,
}

/// Everything a list's card is drawn from.
pub(in crate::core) struct ListView<'a> {
    pub prompt: &'a Prompt,
    pub icon: Icon,
    pub who: Who,
    pub rows: Vec<RowView>,
    pub expires_at: i64,
    pub state: Settled,
    pub during: Option<During>,
}

/// A stored "before" as kept: a list of `{label, value}`.
pub(in crate::core) fn before_of(v: Option<&Value>) -> Option<Vec<(String, String)>> {
    let a = v?.as_array()?;
    Some(
        a.iter()
            .map(|x| {
                (
                    x["label"].as_str().unwrap_or_default().to_string(),
                    x["value"].as_str().unwrap_or_default().to_string(),
                )
            })
            .collect(),
    )
}

/// The action's own label with this text, from what its samples declare.
fn label_of(prompt: &Prompt, text: &str) -> Option<Words> {
    prompt
        .samples
        .iter()
        .flat_map(|s| s.about.iter())
        .map(|a| a.label.clone())
        .find(|l| l.text() == text)
}

fn row(prompt: &Prompt, r: &RowView) -> Tick {
    let mut facts = vec![];
    let mut title = None;
    if let Some(before) = &r.before {
        for (i, (label, value)) in before.iter().enumerate() {
            // The first line names the thing, when there is more to say.
            if i == 0 && before.len() > 1 && !value.is_empty() {
                title = Some(Line::from(Outside::new(value, 200)));
                continue;
            }
            let shown = shown_as(Shows::Line, &Value::String(value.clone()));
            facts.push(match label_of(prompt, label) {
                Some(l) => Fact::new(l, shown),
                None => Fact::bare(shown),
            });
        }
    }
    let obj = r.args.as_object().cloned().unwrap_or_default();
    for k in prompt.fields {
        if k.kind == Shows::Internal {
            continue;
        }
        if let Some(a) = obj.get(k.arg) {
            facts.push(Fact::new(k.label.clone(), shown_as(k.kind, a)));
        }
    }
    Tick {
        value: r.place,
        checked: r.before.is_some(),
        title: title.unwrap_or_else(|| {
            Line::from(Words::fill("Change {}", vec![Slot::Num(r.place.into())]))
        }),
        facts,
        note: r.before.is_none().then_some(UNREAD),
    }
}

pub(in crate::core) fn draw(v: &ListView<'_>) -> Card {
    let asker = match &v.who {
        Who::Agent { shown, .. } => Line::from(Outside::new(shown, 100)),
        Who::Gone(id) => Line::from("Agent ").then(Outside::new(id, 100)),
    };
    let card = Card::new(v.icon, LABEL);
    let said = match v.state {
        Settled::Pending => None,
        Settled::Done | Settled::Approved => Some((
            Icon::CheckCircle,
            "You approved this list. Only the ticked changes were made.",
        )),
        Settled::Declined => Some((Icon::Cancel, "You declined this list. Nothing was made.")),
        Settled::Expired => Some((Icon::Schedule, "This list expired unanswered.")),
    };
    if let Some((icon, said)) = said {
        return card
            .by(asker.then(" asked"))
            .with(Block::Heading(Line::from(QUESTION)))
            .with(Block::State {
                icon,
                said: Line::from(said),
            });
    }
    let mut facts = vec![];
    if let Some(d) = &v.during {
        facts.push(Fact::new(
            Words::new("Your job"),
            match &d.name {
                Some(n) => super::model::Value::Lines(vec![Outside::whole(n, FieldKind::Other)]),
                None => super::model::Value::Words(Words::new("No longer there")),
            },
        ));
    }
    facts.push(Fact::new(
        Words::new("Changes"),
        super::model::Value::Words(Words::fill(
            "{} listed, each by one call of your job's step",
            vec![Slot::Num(v.rows.len() as i64)],
        )),
    ));
    let mut card = card
        .by(asker.then(" asks"))
        .with(Block::Heading(Line::from(QUESTION)))
        .with(Block::Note(Line::from(Words::new(
            "Nothing here has been made. Untick any you don't want; when you say yes, sesh makes the ticked ones, each checked again first.",
        ))))
        .with(Block::Fields(facts));
    if let Some(note) = &v.prompt.note {
        card = card.with(Block::Note(Line::from(note.clone())));
    }
    if v.rows.iter().any(|r| r.before.is_none()) {
        card = card.with(Block::Warn(Words::new(
            "What some of these change couldn't be read; those start unticked.",
        )));
    }
    card = card.with(Block::Ticks {
        name: ROWS,
        rows: v.rows.iter().map(|r| row(v.prompt, r)).collect(),
    });
    card.with(Block::Buttons {
        actions: vec![
            button(
                "yes",
                Words::new("Make the ticked changes"),
                Style::Main,
                &[ROWS],
            ),
            button("no", Words::new("Make none"), Style::Alt, &[]),
        ],
        expires: Some(Time::new(v.expires_at, TimeStyle::Relative)),
    })
}

#[cfg(test)]
mod tests {
    use super::super::{Texts, sample_list};
    use crate::core::testing::probe::PROBE;

    fn drop_action() -> &'static crate::core::declare::Action {
        PROBE.actions.iter().find(|a| a.id == "drop").unwrap()
    }

    #[test]
    fn every_row_is_on_the_card_and_one_unread_starts_unticked() {
        // specs/100 FR-005
        let card = sample_list(&PROBE, drop_action(), &Texts::Plain).unwrap();
        let html = super::super::model::render::card(&card);
        assert!(html.contains("Make the changes you leave ticked?"));
        assert!(html.contains("name=rows value=1 checked"), "{html}");
        assert!(html.contains("name=rows value=2>"), "{html}");
        assert!(html.contains("starts unticked"));
        assert!(
            html.contains("data-collect=rows") || html.contains("data-collect=\"rows\""),
            "{html}"
        );
        // The action's own label, and no standing rule.
        assert!(html.contains("How many now"));
        assert!(!html.contains("Always allow"));
        assert!(!html.contains("Or decide for calls like it"));
    }

    #[test]
    fn a_rows_outside_text_is_escaped_and_never_a_label() {
        // specs/100 FR-005: a hostile title, value and argument.
        let h = "<script>alert(1)</script>";
        let card = sample_list(&PROBE, drop_action(), &Texts::Hostile(h)).unwrap();
        let html = super::super::model::render::card(&card);
        assert!(!html.contains(h));
        assert!(html.contains("&lt;script&gt;"));
    }

    #[test]
    fn a_stored_label_that_isnt_the_actions_own_is_not_shown() {
        let prompt = match &drop_action().does {
            crate::core::declare::Does::Change(c) => c.ask.prompt().unwrap(),
            _ => unreachable!(),
        };
        assert!(super::label_of(prompt, "How many now").is_some());
        assert!(super::label_of(prompt, "Approve all").is_none());
    }
}
