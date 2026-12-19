//! An ask's card (specs/037 contract §8; ADR 0043 d5; specs/012, specs/032,
//! ADR 0038): the person's answer to an agent's change. It is the core's,
//! drawn from the ask the kernel stored and the action's `Prompt`, in one
//! order:
//!
//! - the kind line, "Approval · Robin asks" (the agent's display name;
//!   its id is under "Exactly what will be done"), and the question, the
//!   card's only heading;
//! - what the call is about and the prompt's fields, each drawn as what
//!   its declared kind (`Shows`) says it is: a schedule (its name and when
//!   it runs, in words), a file (resolved from its reference by the core),
//!   a site, a quoted request, a line; an internal value (an element's
//!   number, an id) is not in this view;
//! - notices: an argument the prompt doesn't declare keeps it out of the
//!   summary and opens "Exactly what will be done" with a notice; a
//!   hidden or look-alike character raises one too;
//! - "Exactly what will be done": every argument, raw and whole, under
//!   the prompt's label or, undeclared, its raw name;
//! - the person's choices, then the decision (yes, no) set apart, and,
//!   where the action offers standing rules, "Or decide for calls like
//!   it", folded away, with the scope chosen from the ask's own offer.
//!
//! Every word is the core's or the declaration's `Words`; everything the
//! agent sent is `Outside`. A press decides nothing by itself: it gives
//! the chat the words to send, and the answer is `Kernel::answer`'s once
//! they arrive signed in as the person (`core/answers.rs`, threat model
//! F6): the person's, audited as theirs, the rule saved with it.

use super::model::icon::Icon;
use super::model::words::{Line, Outside, Slot, Time, TimeStyle, Words};
use super::model::{
    Action, Block, CallLabel, CallRow, Card, Fact, FileType, FileView, Mark, Pick, PickInput,
    ScheduleView, SiteView, Stage, Style, Target, Value as Shown,
};
use super::{Opened, bad};
use crate::core::data::AgentRef;
use crate::core::declare::{CHOICES_MAX, ChoiceKind, Does, Prompt, Shows};
use crate::core::kernel::{Answer, Kernel, Refused, Standing};
use crate::core::policy;
use serde_json::Value;
use sesh_core::FieldKind;

const LABEL: Words = Words::new("Approval");

/// What a standing rule covers, under its choices: every call of this
/// action within the scope, whatever else it says, for 90 days.
const RULE_NOTE: Words = Words::new(
    "A rule covers every call of this action within that scope, whatever else the call says, for 90 days.",
);

/// Under the question of an ask a job's or schedule's run made: the
/// person is answering away from the chat the work started in.
const DURING: Words =
    Words::new("Your agent asked this while working on its own, outside any chat.");

/// The names an ask's choices go by on its card, in the prompt's order.
const CHOICE_NAMES: [&str; CHOICES_MAX] = ["choice_0", "choice_1", "choice_2"];

/// A flag's first value: the argument it is read from, if that is `true`.
fn flag_from(args: &Value, from: Option<&str>) -> bool {
    from.and_then(|k| args.get(k))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// A field's value as lines: a string as it is, a list of strings one a
/// line, anything else as its JSON text. Whole: never cut.
fn value_lines(v: &Value, kind: FieldKind) -> Vec<Outside> {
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

/// Whether a value shows a marked hidden or look-alike character.
fn marked(o: &Outside) -> bool {
    let h = o.html();
    h.contains("class=mk") || h.contains("class=na")
}

pub(super) fn button(
    verb: &'static str,
    label: Words,
    style: Style,
    collect: &'static [&'static str],
) -> Action {
    Action {
        verb,
        label,
        style,
        target: Target::Post {
            path: "act",
            collect,
        },
    }
}

/// A scope's values on one line.
fn scope_line(head: &'static str, s: &policy::Scope) -> Line {
    let mut l = Line::from(head);
    for (i, v) in s.values().flatten().enumerate() {
        if i > 0 {
            l = l.then(", ");
        }
        l = l.then(Outside::new(v, 300));
    }
    l
}

/// Where an ask stands, as its card says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Settled {
    Pending,
    Done,
    Approved,
    Declined,
    Expired,
}

/// Who asks, as the agents file has them now.
pub(in crate::core) enum Who {
    Agent {
        shown: String,
        id: String,
    },
    /// No longer in the agents file.
    Gone(String),
}

/// A file a `Shows::File` field names, as the core read it from the
/// reference: its name (outside text), type and size.
#[derive(Clone, Debug)]
pub(in crate::core) struct AskFile {
    pub name: String,
    pub mime: String,
    pub size: i64,
}

/// The job or schedule whose run made an ask, outside any chat
/// (specs/091).
#[derive(Clone, Debug)]
pub(in crate::core) struct During {
    pub kind: crate::core::runs::Background,
    /// Its name, as its feature keeps it (outside text); `None` once it
    /// is gone or couldn't be read.
    pub name: Option<String>,
}

/// Everything an ask's card is drawn from.
pub(in crate::core) struct AskView<'a> {
    pub prompt: &'a Prompt,
    pub change: &'a crate::core::declare::Change,
    pub icon: Icon,
    pub who: Who,
    pub args: Value,
    pub expires_at: i64,
    pub state: Settled,
    /// The ask was made in a stored chat, which a `PostIn` choice offers.
    pub here: bool,
    /// What the call is about, read from the owner's rows
    /// (`Prompt::about`); `None` when it couldn't be read.
    pub about: Option<Vec<crate::core::declare::Described>>,
    /// The files its `Shows::File` fields name, in order, one for each
    /// reference a field holds (a field may hold a list of them); `None`
    /// for a reference that names none (gone, expired, another's).
    pub files: Vec<Option<AskFile>>,
    /// The job or schedule whose run asked; `None` for a chat's ask.
    pub during: Option<During>,
}

/// How many references a `Shows::File` field's value holds: one for a
/// string, one for each element of a list, whatever the element is.
pub(in crate::core) fn file_refs(v: &Value) -> Vec<Option<&str>> {
    match v {
        Value::Array(xs) => xs.iter().map(Value::as_str).collect(),
        Value::Null => vec![],
        one => vec![one.as_str()],
    }
}

/// The days of the week as a schedule takes them, Monday first, and how a
/// card says each, alone and as one of several.
const DAYS: [(&str, &str); 7] = [
    ("mon", "Mondays"),
    ("tue", "Tuesdays"),
    ("wed", "Wednesdays"),
    ("thu", "Thursdays"),
    ("fri", "Fridays"),
    ("sat", "Saturdays"),
    ("sun", "Sundays"),
];

/// "HH:MM", as a time of day.
fn clock_of(v: &Value) -> Option<(u8, u8)> {
    let (h, m) = v.as_str()?.split_once(':')?;
    let (h, m): (u8, u8) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some((h, m))
}

/// Days of the week, `mon` to `sun`, as which of the seven.
fn days_of(v: &Value) -> Option<[bool; 7]> {
    let mut on = [false; 7];
    for d in v.as_array()? {
        let i = DAYS.iter().position(|(k, _)| Some(*k) == d.as_str())?;
        on[i] = true;
    }
    on.iter().any(|x| *x).then_some(on)
}

/// Which days, in words: "Every day", "Weekdays", "Fridays", "Mondays and
/// Thursdays".
fn days_words(on: [bool; 7]) -> Line {
    if on.iter().all(|x| *x) {
        return Line::from("Every day");
    }
    if on == [true, true, true, true, true, false, false] {
        return Line::from("Weekdays");
    }
    if on == [false, false, false, false, false, true, true] {
        return Line::from("Weekends");
    }
    let names: Vec<&'static str> = DAYS
        .iter()
        .zip(on)
        .filter(|(_, x)| *x)
        .map(|((_, n), _)| *n)
        .collect();
    let mut l = Line::new();
    for (i, n) in names.iter().enumerate() {
        if i > 0 {
            l = l.then(if i + 1 == names.len() { " and " } else { ", " });
        }
        l = l.then(Words::new(n));
    }
    l
}

/// How often, in words: "Every hour", "Every 6 hours".
fn every_words(minutes: u64) -> Option<Words> {
    let n = i64::try_from(minutes).ok().filter(|n| *n > 0)?;
    Some(match n {
        60 => Words::new("Every hour"),
        1440 => Words::new("Every day"),
        n if n % 1440 == 0 => Words::fill("Every {} days", vec![Slot::Num(n / 1440)]),
        n if n % 60 == 0 => Words::fill("Every {} hours", vec![Slot::Num(n / 60)]),
        n => Words::fill("Every {} minutes", vec![Slot::Num(n)]),
    })
}

/// A schedule's parts as the call or its stored row gives them.
#[derive(Default)]
struct When<'v> {
    name: Option<Outside>,
    every: Option<&'v Value>,
    at: Option<&'v Value>,
    days: Option<&'v Value>,
    until: Option<&'v Value>,
    runs: Option<String>,
}

impl When<'_> {
    fn any(&self) -> bool {
        self.name.is_some()
            || self.every.is_some()
            || self.at.is_some()
            || self.days.is_some()
            || self.until.is_some()
            || self.runs.is_some()
    }

    /// The schedule in words, or `None` if a part isn't one a card can
    /// say (then each part is shown as it came).
    fn said(&self) -> Option<Line> {
        let mut parts: Vec<Line> = vec![];
        let days = match self.days {
            Some(d) => Some(days_of(d)?),
            None => None,
        };
        match (self.at.map(clock_of), days) {
            (Some(None), _) => return None,
            (Some(Some((h, m))), d) => parts.push(
                d.map(days_words)
                    .unwrap_or_else(|| Line::from("Every day"))
                    .then(Words::fill(" at {}", vec![Slot::Clock(h, m)])),
            ),
            (None, Some(d)) => parts.push(days_words(d)),
            (None, None) => {}
        }
        if let Some(e) = self.every {
            parts.push(Line::from(every_words(e.as_u64()?)?));
        }
        if let Some(r) = &self.runs {
            let mut c = r.chars();
            let first: String = c
                .next()
                .map(|f| f.to_uppercase().chain(c).collect())
                .unwrap_or_default();
            parts.push(Line::from(Outside::new(&first, 300)));
        }
        if let Some(u) = self.until {
            let d: jiff::civil::Date = u.as_str()?.parse().ok()?;
            parts.push(Line::from(Words::fill("until {}", vec![Slot::Date(d)])));
        }
        let mut l = Line::new();
        for (i, p) in parts.into_iter().enumerate() {
            if i > 0 {
                l = l.then(" · ");
            }
            l = l.and(p);
        }
        Some(l)
    }
}

/// What a fact of kind `kind` with value `v` is drawn as (not a schedule's
/// part, not a file, not internal).
pub(super) fn shown_as(kind: Shows, v: &Value) -> Shown {
    match (kind, v) {
        (Shows::Quote, Value::String(s)) => Shown::Quote(Outside::whole(s, FieldKind::Text)),
        (Shows::Site, Value::String(s)) => Shown::Site(SiteView::of(s)),
        (Shows::Steps, Value::String(s)) => Shown::Track(s.lines().map(planned).collect()),
        _ => Shown::Lines(value_lines(v, kind.escape())),
    }
}

/// One line of a plan as a step not yet begun: its title, what it is
/// for and a note under it, with a tab between, each outside text.
fn planned(line: &str) -> Stage {
    let mut parts = line.split('\t');
    let mut part = || {
        parts
            .next()
            .filter(|p| !p.trim().is_empty())
            .map(|p| Line::from(Outside::whole(p, FieldKind::Other)))
    };
    Stage {
        mark: Mark::Open,
        title: part().unwrap_or_default(),
        about: part(),
        under: part(),
    }
}

/// Every outside text a shown value holds, for the look-alike check.
fn outsides(v: &Shown) -> Vec<&Outside> {
    match v {
        Shown::Track(stages) => stages
            .iter()
            .flat_map(|s| std::iter::once(&s.title).chain(&s.about).chain(&s.under))
            .flat_map(Line::outsides)
            .collect(),
        Shown::Outside(o) | Shown::Quote(o) => vec![o],
        Shown::Lines(ls) => ls.iter().collect(),
        Shown::Site(s) => vec![&s.address],
        Shown::File(f) => f.name.iter().collect(),
        Shown::Schedule(s) => s.name.iter().collect(),
        Shown::Words(_) | Shown::Line(_) | Shown::Time(_) => vec![],
    }
}

/// An ask's card, drawn from the ask alone (and so from a fixture).
pub(in crate::core) fn draw(v: &AskView<'_>) -> Card {
    let (prompt, change) = (v.prompt, v.change);
    let asker = match &v.who {
        Who::Agent { shown, .. } => Line::from(Outside::new(shown, 100)),
        Who::Gone(id) => Line::from("Agent ").then(Outside::new(id, 100)),
    };
    let card = Card::new(v.icon, LABEL);
    let said = match v.state {
        Settled::Pending => None,
        Settled::Done => Some((Icon::CheckCircle, "You approved this, and it was done.")),
        Settled::Approved => Some((Icon::CheckCircle, "You approved this.")),
        Settled::Declined => Some((Icon::Cancel, "You declined this.")),
        Settled::Expired => Some((Icon::Schedule, "This request expired unanswered.")),
    };
    if let Some((icon, said)) = said {
        return card
            .by(asker.then(" asked"))
            .with(Block::Heading(Line::from(prompt.question.clone())))
            .with(Block::State {
                icon,
                said: Line::from(said),
            });
    }
    let args = &v.args;
    let obj = args.as_object().cloned().unwrap_or_default();
    let mut facts: Vec<Fact> = vec![];
    let mut call: Vec<CallRow> = vec![];
    let mut when = When::default();
    // Where the schedule goes among the facts: where its first part is.
    let mut when_at = None;
    let mut when_raw: Vec<Fact> = vec![];
    // What it is about first: the stored values under the feature's labels.
    for d in v
        .about
        .iter()
        .flatten()
        .take(crate::core::declare::ABOUT_MAX)
    {
        if d.kind.schedule() {
            when_at.get_or_insert(facts.len());
            match d.kind {
                Shows::Name => when.name = Some(Outside::whole(&d.value, FieldKind::Other)),
                _ => when.runs = Some(d.value.clone()),
            }
            when_raw.push(Fact::new(
                d.label.clone(),
                Shown::Lines(vec![Outside::whole(&d.value, FieldKind::Other)]),
            ));
            continue;
        }
        let shown = shown_as(d.kind, &Value::String(d.value.clone()));
        facts.push(Fact::new(d.label.clone(), shown));
    }
    // Which job or schedule asked, before anything else (specs/091).
    if let Some(d) = &v.during {
        let label = match d.kind {
            crate::core::runs::Background::Job => Words::new("Your job"),
            crate::core::runs::Background::Schedule => Words::new("Your schedule"),
        };
        let value = match &d.name {
            Some(n) => Shown::Lines(vec![Outside::whole(n, FieldKind::Other)]),
            None => Shown::Words(Words::new("No longer there")),
        };
        facts.insert(0, Fact::new(label, value));
        when_at = when_at.map(|i| i + 1);
    }
    let mut files = v.files.iter();
    for k in prompt.fields {
        let Some(a) = obj.get(k.arg) else {
            continue;
        };
        call.push(CallRow {
            label: CallLabel::Ours(k.label.clone()),
            value: value_lines(a, k.kind.escape()),
        });
        match k.kind {
            Shows::Internal => {}
            Shows::File => {
                for _ in file_refs(a) {
                    let file = files.next().cloned().flatten();
                    facts.push(Fact::new(
                        k.label.clone(),
                        Shown::File(match file {
                            Some(f) => FileView {
                                kind: FileType::of(&f.mime, &f.name),
                                name: Some(Outside::whole(&f.name, FieldKind::Other)),
                                size: Some(f.size),
                            },
                            None => FileView {
                                name: None,
                                kind: FileType::Other,
                                size: None,
                            },
                        }),
                    ));
                }
            }
            kind if kind.schedule() => {
                when_at.get_or_insert(facts.len());
                match kind {
                    Shows::Name => {
                        when.name = Some(match a {
                            Value::String(s) => Outside::whole(s, FieldKind::Other),
                            other => Outside::whole(&other.to_string(), FieldKind::Other),
                        })
                    }
                    Shows::Every => when.every = Some(a),
                    Shows::At => when.at = Some(a),
                    Shows::Days => when.days = Some(a),
                    Shows::Until => when.until = Some(a),
                    _ => when.runs = a.as_str().map(str::to_string),
                }
                when_raw.push(Fact::new(
                    k.label.clone(),
                    Shown::Lines(value_lines(a, FieldKind::Other)),
                ));
            }
            kind => facts.push(Fact::new(k.label.clone(), shown_as(kind, a))),
        }
    }
    if when.any() {
        let at = when_at.unwrap_or(0).min(facts.len());
        match when.said() {
            Some(said) => facts.insert(
                at,
                Fact::bare(Shown::Schedule(ScheduleView {
                    name: when.name,
                    when: said,
                })),
            ),
            // A part a card can't say: each as it came.
            None => {
                for (i, f) in when_raw.into_iter().enumerate() {
                    facts.insert(at + i, f);
                }
            }
        }
    }
    let mut unplaced = false;
    for (name, a) in &obj {
        if prompt.fields.iter().any(|k| k.arg == name) {
            continue;
        }
        unplaced = true;
        call.push(CallRow {
            // The agent's name for it: outside text, never a label.
            label: CallLabel::Theirs(Outside::new(name, 200)),
            value: value_lines(a, FieldKind::Other),
        });
    }
    let hidden = facts
        .iter()
        .flat_map(|f| outsides(&f.value))
        .chain(call.iter().flat_map(|r| r.value.iter()))
        .any(marked);
    let mut card = card
        .by(asker.then(" asks"))
        .with(Block::Heading(Line::from(prompt.question.clone())));
    if let Some(note) = &prompt.note {
        card = card.with(Block::Note(Line::from(note.clone())));
    }
    if v.during.is_some() {
        card = card.with(Block::Note(Line::from(DURING)));
    }
    if !facts.is_empty() {
        card = card.with(Block::Fields(facts));
    }
    if prompt.about.is_some() && v.about.is_none() {
        card = card.with(Block::Warn(Words::new(
            "What this is about couldn't be read just now. Decline it if you aren't sure.",
        )));
    }
    if hidden {
        card = card.with(Block::Warn(Words::new(
            "Some of this holds hidden or look-alike characters, marked in place. Read it closely.",
        )));
    }
    if unplaced {
        card = card.with(Block::Warn(Words::new(
            "This request holds more than the summary shows. Read all of it before you answer.",
        )));
    }
    // Who asks, by the id the agents file has, then every argument.
    let (Who::Agent { id, .. } | Who::Gone(id)) = &v.who;
    call.insert(
        0,
        CallRow {
            label: CallLabel::Ours(Words::new("Agent")),
            value: vec![Outside::new(id, 100)],
        },
    );
    card = card.with(Block::Details {
        key: "call",
        summary: Words::new("Exactly what will be done"),
        open: hidden || unplaced,
        blocks: vec![Block::Call(call)],
    });
    // What only the person chooses, sent with their yes.
    let n = prompt.choices.len().min(CHOICES_MAX);
    if n > 0 {
        let asker = match &v.who {
            Who::Agent { shown, .. } => Outside::new(shown, 100),
            Who::Gone(id) => Outside::new(id, 100),
        };
        let picks = prompt.choices[..n]
            .iter()
            .zip(CHOICE_NAMES)
            .map(|(c, name)| Pick {
                name,
                label: Line::from(c.label.clone()),
                input: match c.kind {
                    ChoiceKind::PostIn => {
                        let mut options = vec![];
                        if v.here {
                            options.push(("chat", Line::from("This chat"), true));
                        }
                        options.push((
                            "main",
                            Line::from("My main chat with ").then(asker.clone()),
                            !v.here,
                        ));
                        PickInput::One(options)
                    }
                    ChoiceKind::Flag { from } => PickInput::Tick {
                        checked: flag_from(args, from),
                    },
                },
            })
            .collect();
        card = card.with(Block::Pick(picks));
    }
    card = card.with(Block::Buttons {
        actions: vec![
            button("yes", prompt.yes.clone(), Style::Main, &CHOICE_NAMES[..n]),
            button("no", prompt.no.clone(), Style::Alt, &[]),
        ],
        expires: Some(Time::new(v.expires_at, TimeStyle::Relative)),
    });
    let call = policy::scope_of(change.scope, args);
    if let Some(offer) = policy::offer(change.scope, change.rule_may(args), &call) {
        let mut options = vec![("narrow", scope_line("Only ", &offer.narrow), true)];
        if offer.wide != offer.narrow {
            options.push(("wide", scope_line("Also ", &offer.wide), false));
        }
        card = card.with(Block::Details {
            key: "rule",
            summary: Words::new("Or decide for calls like it"),
            open: false,
            blocks: vec![
                Block::Pick(vec![
                    Pick {
                        name: "scope",
                        label: Line::from("For calls to"),
                        input: PickInput::One(options),
                    },
                    Pick {
                        name: "mine",
                        label: Line::from("Only for this agent"),
                        input: PickInput::Tick { checked: true },
                    },
                ]),
                // What a rule doesn't limit, and how long it lasts
                // (threat model F21).
                Block::Note(Line::from(RULE_NOTE)),
                Block::Buttons {
                    actions: vec![
                        button(
                            "always_allow",
                            Words::new("Always allow"),
                            Style::Small,
                            &["scope", "mine"],
                        ),
                        button(
                            "always_deny",
                            Words::new("Always deny"),
                            Style::Small,
                            &["scope", "mine"],
                        ),
                    ],
                    expires: None,
                },
            ],
        });
    }
    card
}

impl Kernel {
    fn prompt_of(
        &self,
        feature: &str,
        action: &str,
    ) -> Option<(&'static Prompt, &'static crate::core::declare::Change, Icon)> {
        let f = self.registry.iter().find(|f| f.id == feature)?;
        let a = f.actions.iter().find(|a| a.id == action)?;
        let Does::Change(c) = &a.does else {
            return None;
        };
        let p = c.ask.prompt()?;
        Some((p, c, super::ask_icon(f)))
    }

    pub(in crate::core) async fn ask_card(
        &self,
        o: &Opened,
    ) -> Result<super::model::Card, Refused> {
        let id = o.about.clone().ok_or_else(bad)?;
        let ask = self
            .in_tx(&o.owner, |rows| {
                Box::pin(async move { crate::core::asks::get(&rows, &id).await })
            })
            .await
            .map_err(|_| Refused {
                status: 503,
                message: "Approvals are unavailable.".into(),
            })?
            .ok_or_else(bad)?;
        let (prompt, change, icon) = self.prompt_of(&ask.feature, &ask.action).ok_or_else(bad)?;
        let pending = ask.state == "pending" && ask.expires_at > self.now();
        let state = if pending {
            Settled::Pending
        } else {
            match (ask.state.as_str(), ask.outcome.as_deref()) {
                ("done", Some("done")) => Settled::Done,
                ("done", _) | ("running", _) => Settled::Approved,
                ("denied", _) => Settled::Declined,
                _ => Settled::Expired,
            }
        };
        let who = match self.directory.agent(&ask.agent) {
            Some(a) => Who::Agent {
                shown: a.name,
                id: a.id,
            },
            None => Who::Gone(ask.agent.clone()),
        };
        let run = self.run_of_ask(&ask).await;
        let during = match &run {
            Some(r) if pending => self.during_of(o, r).await,
            _ => None,
        };
        // A job's list: every row on one card (specs/100).
        if crate::core::lists::is_list(&ask.identity)
            && let crate::core::declare::InJob::Listed(listing) = change.in_job
        {
            let read = ask.id.clone();
            let rows = if pending {
                self.in_tx(&o.owner, |r| {
                    Box::pin(async move { crate::core::lists::of_ask(&r, &read).await })
                })
                .await
                .map_err(|_| Refused {
                    status: 503,
                    message: "Approvals are unavailable.".into(),
                })?
            } else {
                vec![]
            };
            let (stages, at) = match &run {
                Some(r) if pending => self.stages_of(o, r).await,
                _ => (vec![], 0),
            };
            let _ = during;
            return Ok(super::list::draw(&super::list::ListView {
                listing,
                icon,
                who,
                rows: rows
                    .iter()
                    .map(|r| super::list::RowView {
                        place: u32::try_from(r.place).unwrap_or(0),
                        args: r.args.clone().unwrap_or(Value::Null),
                        now: super::list::now_of(r.before.as_ref()),
                    })
                    .collect(),
                expires_at: ask.expires_at,
                state,
                stages,
                at,
            }));
        }
        let here = !prompt.choices.is_empty() && self.chat_of_ask(&ask).await.is_some();
        let about = match (prompt.about, pending) {
            (Some(about), true) => self.ask_about(o, &ask, run.as_ref(), about).await,
            _ => Some(vec![]),
        };
        let args = ask.args.clone().unwrap_or(Value::Null);
        let files = if pending {
            self.ask_files(o, &ask, prompt, &args).await
        } else {
            vec![]
        };
        Ok(draw(&AskView {
            prompt,
            change,
            icon,
            who,
            args,
            expires_at: ask.expires_at,
            state,
            here,
            about,
            files,
            during,
        }))
    }

    /// The run that made ask `ask`, if it is still kept.
    async fn run_of_ask(&self, ask: &crate::core::asks::Ask) -> Option<crate::core::runs::Run> {
        let (owner, run) = (crate::core::cx::Owner(ask.owner.clone()), ask.run);
        self.in_tx(&owner, |rows| {
            Box::pin(
                async move { crate::core::runs::get(&rows, crate::core::cx::RunId(run)).await },
            )
        })
        .await
        .ok()
        .flatten()
    }

    /// Which job or schedule a run is one of, named by the feature whose
    /// source made it due, read as the person in a transaction of theirs
    /// that is always rolled back; `None` for a chat's run (specs/091).
    async fn during_of(&self, o: &Opened, run: &crate::core::runs::Run) -> Option<During> {
        let kind = run.source_kind.background()?;
        let name = async {
            let f = self
                .registry
                .iter()
                .copied()
                .find(|f| Some(f.id) == run.feature.as_deref())?;
            let src = f.runs?;
            let mut conn = self.pool.conn().await.ok()?;
            let scope = crate::core::data::Scope::owner(o.owner.as_str()).ok()?;
            let tx = conn.begin(scope).await.ok()?;
            let actor = Self::person_of(o);
            let added = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let r = {
                let mut cx = crate::core::cx::Cx::new(
                    self,
                    f,
                    &o.owner,
                    &actor,
                    tx.rows(),
                    self.now(),
                    added,
                );
                src.named(&mut cx, kind, run.source.clone()).await
            };
            let _ = tx.rollback().await;
            r.ok().flatten()
        }
        .await;
        Some(During { kind, name })
    }

    /// The steps of the job whose run made a list, read as the person in
    /// a transaction of theirs that is always rolled back (specs/100).
    async fn stages_of(
        &self,
        o: &Opened,
        run: &crate::core::runs::Run,
    ) -> (Vec<(String, bool)>, usize) {
        let read = async {
            let f = self
                .registry
                .iter()
                .copied()
                .find(|f| Some(f.id) == run.feature.as_deref())?;
            let src = f.runs?;
            let mut conn = self.pool.conn().await.ok()?;
            let scope = crate::core::data::Scope::owner(o.owner.as_str()).ok()?;
            let tx = conn.begin(scope).await.ok()?;
            let actor = Self::person_of(o);
            let added = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let r = {
                let mut cx = crate::core::cx::Cx::new(
                    self,
                    f,
                    &o.owner,
                    &actor,
                    tx.rows(),
                    self.now(),
                    added,
                );
                src.stages(&mut cx, run.source.clone()).await
            };
            let _ = tx.rollback().await;
            r.ok()
        };
        read.await.unwrap_or_default()
    }

    /// The files an ask's `Shows::File` fields name, in order, one for
    /// each reference, read from the references the asking agent holds
    /// for this owner; none for a reference that names nothing (any more).
    async fn ask_files(
        &self,
        o: &Opened,
        ask: &crate::core::asks::Ask,
        prompt: &Prompt,
        args: &Value,
    ) -> Vec<Option<AskFile>> {
        let mut out = vec![];
        let refs = prompt
            .fields
            .iter()
            .filter(|k| k.kind == Shows::File)
            .filter_map(|k| args.get(k.arg))
            .flat_map(file_refs);
        for r in refs {
            let Some(r) = r else {
                out.push(None);
                continue;
            };
            let (r, agent, now) = (r.to_string(), ask.agent.clone(), self.now());
            let found = self
                .in_tx(&o.owner, |rows| {
                    Box::pin(async move {
                        rows.query_opt(
                            "SELECT name, mime, size FROM file_refs \
                             WHERE id = $1 AND agent = $2 AND expires_at > $3",
                            &[&r, &AgentRef(&agent), &now],
                        )
                        .await
                    })
                })
                .await
                .ok()
                .flatten();
            out.push(found.map(|row| AskFile {
                name: row.get("name"),
                mime: row.get("mime"),
                size: row.get("size"),
            }));
        }
        out
    }

    /// What ask `ask` is about (`Prompt::about`), read as the person in a
    /// transaction of theirs that is always rolled back; `None` when it
    /// can't be read.
    async fn ask_about(
        &self,
        o: &Opened,
        ask: &crate::core::asks::Ask,
        run: Option<&crate::core::runs::Run>,
        about: crate::core::declare::About,
    ) -> Option<Vec<crate::core::declare::Described>> {
        let f = self
            .registry
            .iter()
            .copied()
            .find(|f| f.id == ask.feature)?;
        let mut conn = self.pool.conn().await.ok()?;
        let scope = crate::core::data::Scope::owner(o.owner.as_str()).ok()?;
        let tx = conn.begin(scope).await.ok()?;
        let actor = Self::person_of(o);
        let added = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let r = {
            let mut cx =
                crate::core::cx::Cx::new(self, f, &o.owner, &actor, tx.rows(), self.now(), added)
                    .for_agent(Some(&ask.agent));
            // In the run that asked, so the feature can say what that run
            // did before it (specs/091).
            if let Some(r) = run {
                cx = cx.in_run(r);
            }
            about(&mut cx, ask.args.clone().unwrap_or(Value::Null)).await
        };
        let _ = tx.rollback().await;
        r.ok()
    }

    /// The stored chat ask `ask` was made in, if it was made in one: its
    /// run's, when that run is about a chat.
    async fn chat_of_ask(&self, ask: &crate::core::asks::Ask) -> Option<String> {
        let r = self.run_of_ask(ask).await?;
        (r.source_kind == crate::core::runs::SourceKind::Chat)
            .then_some(r.chat)
            .flatten()
            .filter(|c| !c.is_empty())
    }

    /// What the person chose with their yes to `ask`, from what its card
    /// sent: each of the prompt's choices, checked; one not sent, or not
    /// offered, takes its default (this chat if there is one; a flag from
    /// its argument). Never anything the prompt doesn't offer.
    pub(in crate::core) async fn chosen_of(
        &self,
        ask: &crate::core::asks::Ask,
        sent: &Value,
    ) -> Value {
        let Some((prompt, _, _)) = self.prompt_of(&ask.feature, &ask.action) else {
            return Value::Null;
        };
        if prompt.choices.is_empty() {
            return Value::Null;
        }
        let here = self.chat_of_ask(ask).await;
        let args = ask.args.clone().unwrap_or(Value::Null);
        let mut out = serde_json::Map::new();
        for (c, name) in prompt.choices.iter().zip(CHOICE_NAMES) {
            let got = &sent[name];
            let v = match c.kind {
                ChoiceKind::PostIn => {
                    let chat = match got.as_str() {
                        Some("main") => None,
                        _ => here.clone(),
                    };
                    serde_json::json!({ "chat": chat })
                }
                ChoiceKind::Flag { from } => {
                    Value::Bool(got.as_bool().unwrap_or_else(|| flag_from(&args, from)))
                }
            };
            out.insert(c.key.to_string(), v);
        }
        Value::Object(out)
    }

    /// The person's answer on an ask's card.
    pub(in crate::core) async fn ask_act(
        &self,
        o: &Opened,
        verb: &str,
        sent: &Value,
    ) -> Result<super::Acted, Refused> {
        let id = o.about.clone().ok_or_else(bad)?;
        let answer = match verb {
            "yes" => Answer::Yes,
            "no" => Answer::No,
            "always_allow" | "always_deny" => {
                // The scope is the ask's own offer, by the choice's name.
                let read = id.clone();
                let ask = self
                    .in_tx(&o.owner, |rows| {
                        Box::pin(async move { crate::core::asks::get(&rows, &read).await })
                    })
                    .await
                    .ok()
                    .flatten()
                    .ok_or_else(bad)?;
                // A list offers no standing rule (specs/100).
                if crate::core::lists::is_list(&ask.identity) {
                    return Err(Refused {
                        status: 400,
                        message: "This card has no such button.".into(),
                    });
                }
                let (_, change, _) = self.prompt_of(&ask.feature, &ask.action).ok_or_else(bad)?;
                let args = ask.args.as_ref().unwrap_or(&Value::Null);
                let call = policy::scope_of(change.scope, args);
                let offer =
                    policy::offer(change.scope, change.rule_may(args), &call).ok_or(Refused {
                        status: 400,
                        message: "This action offers no standing rule.".into(),
                    })?;
                let chosen = match sent["scope"].as_str() {
                    Some("wide") => offer.wide,
                    _ => offer.narrow,
                };
                let s = Standing {
                    scope: serde_json::to_value(chosen).unwrap_or(Value::Null),
                    this_agent_only: sent["mine"].as_bool().unwrap_or(true),
                    expires_at: None,
                };
                if verb == "always_allow" {
                    Answer::AlwaysAllow(s)
                } else {
                    Answer::AlwaysDeny(s)
                }
            }
            _ => {
                return Err(Refused {
                    status: 400,
                    message: "This card has no such button.".into(),
                });
            }
        };
        // The press decides nothing: it is sent in the person's signed-in
        // chat to count (threat model F6, `core/answers.rs`).
        let read = id.clone();
        let ask = self
            .in_tx(&o.owner, |rows| {
                Box::pin(async move { crate::core::asks::get(&rows, &read).await })
            })
            .await
            .map_err(|_| Refused {
                status: 503,
                message: "Approvals are unavailable.".into(),
            })?
            .ok_or_else(bad)?;
        if ask.state != "pending" {
            return Err(Refused {
                status: 409,
                message: super::USED.into(),
            });
        }
        if ask.expires_at <= self.now() {
            return Err(Refused {
                status: 410,
                message: "This request has expired.".into(),
            });
        }
        let words = self.offer_answer(&o.owner, &id, ask.expires_at, answer, sent)?;
        Ok(super::Acted::Chat(words))
    }

    /// The card for what ask `id`'s approved call waits on: the connect
    /// card of its feature, or the service's confirmation.
    pub(in crate::core) async fn waits_link(
        &self,
        owner: &crate::core::cx::Owner,
        id: &str,
        w: &crate::core::kernel::Waits,
    ) -> Option<super::CardLink> {
        use crate::core::kernel::Waits;
        let read = id.to_string();
        let ask = self
            .in_tx(owner, |rows| {
                Box::pin(async move { crate::core::asks::get(&rows, &read).await })
            })
            .await
            .ok()
            .flatten()?;
        let agent = crate::core::cx::AgentId(ask.agent.clone());
        match w {
            Waits::Connect => self.connect_link(owner, &ask.feature, Some(&agent)).await,
            Waits::Confirm(c) => {
                let c = self.confirmation(owner, c).await.ok().flatten()?;
                let left = (c.expires_at - self.now()).max(60);
                self.grant_card(
                    owner,
                    super::CORE,
                    super::CONFIRM,
                    Some(&c.id),
                    Some(&agent),
                    left,
                    false,
                )
                .await
                .ok()
            }
        }
    }
}
