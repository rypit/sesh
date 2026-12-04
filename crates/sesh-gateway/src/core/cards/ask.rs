//! An ask's card (specs/037 contract §8; ADR 0043 d5; specs/012, specs/032,
//! ADR 0038): the person's answer to an agent's change. It is the core's,
//! drawn from the ask the kernel stored and the action's `Prompt`:
//!
//! - who asks (the agent's display name and id, as the agents file has
//!   them), the question and the buttons in the action's own words;
//! - the fields the prompt names first, under its labels, every value
//!   whole in its own box; an argument it doesn't name is marked as
//!   another argument, kept out of the summary, and opens "Exactly what
//!   will be done" with a notice; a hidden or look-alike character raises
//!   a notice too;
//! - "Always allow" and "Always deny" only where the action offers
//!   standing rules, with the scope chosen from the ask's own offer.
//!
//! Every word is the core's or the declaration's `Words`; everything the
//! agent sent is `Outside`. An answer is `Kernel::answer`'s: the person's,
//! audited as theirs, the rule saved first.

use super::model::icon::Icon;
use super::model::words::{Line, Outside, Time, TimeStyle, Words};
use super::model::{Action, Block, CallRow, Card, Pick, PickInput, Style, Target};
use super::{Opened, bad};
use crate::core::declare::{CHOICES_MAX, ChoiceKind, Does, Prompt};
use crate::core::kernel::{Answer, Answered, Kernel, Refused, Standing};
use crate::core::policy;
use serde_json::Value;
use sesh_core::FieldKind;

const LABEL: Words = Words::new("Approval");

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

fn button(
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
pub(in crate::core) enum Settled {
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
}

/// An ask's card, drawn from the ask alone (and so from a fixture).
pub(in crate::core) fn draw(v: &AskView<'_>) -> Card {
    let (prompt, change) = (v.prompt, v.change);
    let card = Card::new(v.icon, LABEL);
    let said = match v.state {
        Settled::Pending => None,
        Settled::Done => Some("You approved this, and it was done."),
        Settled::Approved => Some("You approved this."),
        Settled::Declined => Some("You declined this."),
        Settled::Expired => Some("This request expired unanswered."),
    };
    if let Some(said) = said {
        return card
            .with(Block::Heading(Line::from(prompt.question.clone())))
            .with(Block::Note(Line::from(said)));
    }
    let who = match &v.who {
        Who::Agent { shown, id } => Line::from(Outside::new(shown, 100))
            .then(" (")
            .then(Outside::new(id, 100))
            .then(")"),
        Who::Gone(id) => Line::from("Agent ").then(Outside::new(id, 100)),
    };
    let args = &v.args;
    let obj = args.as_object().cloned().unwrap_or_default();
    let mut summary = vec![];
    let mut full = vec![];
    let mut hidden = false;
    // What it is about first: the stored values under the feature's labels.
    for d in v
        .about
        .iter()
        .flatten()
        .take(crate::core::declare::ABOUT_MAX)
    {
        let value = vec![Outside::whole(&d.value, d.kind)];
        hidden |= value.iter().any(marked);
        summary.push(CallRow {
            label: Outside::new(&d.label.text(), 200),
            extra: false,
            kind: d.kind,
            value,
        });
    }
    for k in prompt.fields {
        if let Some(v) = obj.get(k.arg) {
            let value = value_lines(v, k.kind);
            hidden |= value.iter().any(marked);
            let row = || CallRow {
                label: Outside::new(&k.label.text(), 200),
                extra: false,
                kind: k.kind,
                value: value_lines(v, k.kind),
            };
            summary.push(row());
            full.push(row());
        }
    }
    let mut unplaced = false;
    for (name, v) in &obj {
        if prompt.fields.iter().any(|k| k.arg == name) {
            continue;
        }
        unplaced = true;
        let value = value_lines(v, FieldKind::Other);
        hidden |= value.iter().any(marked);
        full.push(CallRow {
            // The agent's name for it: outside text, never a label.
            label: Outside::new(name, 200),
            extra: true,
            kind: FieldKind::Other,
            value,
        });
    }
    let mut card = card
        .with(Block::Note(who.then(" asks:")))
        .with(Block::Heading(Line::from(prompt.question.clone())));
    if !summary.is_empty() {
        card = card.with(Block::Call {
            rows: summary,
            full: false,
        });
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
    card = card.with(Block::Details {
        key: "call",
        summary: Words::new("Exactly what will be done"),
        open: hidden || unplaced,
        blocks: vec![Block::Call {
            rows: full,
            full: true,
        }],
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
        expires: Some(Time::new(v.expires_at, TimeStyle::DateTime)),
    });
    let call = policy::scope_of(change.scope, args);
    if let Some(offer) = policy::offer(change.scope, change.standing, &call) {
        let mut options = vec![("narrow", scope_line("Only ", &offer.narrow), true)];
        if offer.wide != offer.narrow {
            options.push(("wide", scope_line("Also ", &offer.wide), false));
        }
        card = card
            .with(Block::Subheading(Words::new("Or decide for calls like it")))
            .with(Block::Pick(vec![
                Pick {
                    name: "scope",
                    label: Line::from("For"),
                    input: PickInput::One(options),
                },
                Pick {
                    name: "mine",
                    label: Line::from("Only for this agent"),
                    input: PickInput::Tick { checked: true },
                },
            ]))
            .with(Block::Buttons {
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
        // The icon of the feature that asks: its first card's, by the
        // declaration, never by any text.
        let icon = f
            .cards
            .first()
            .map(|c| c.icon)
            .unwrap_or(Icon::VerifiedUser);
        Some((p, c, icon))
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
                shown: a.display_name.clone().unwrap_or_else(|| "sesh".into()),
                id: a.name,
            },
            None => Who::Gone(ask.agent.clone()),
        };
        let here = !prompt.choices.is_empty() && self.chat_of_ask(&ask).await.is_some();
        let about = match (prompt.about, pending) {
            (Some(about), true) => self.ask_about(o, &ask, about).await,
            _ => Some(vec![]),
        };
        Ok(draw(&AskView {
            prompt,
            change,
            icon,
            who,
            args: ask.args.clone().unwrap_or(Value::Null),
            expires_at: ask.expires_at,
            state,
            here,
            about,
        }))
    }

    /// What ask `ask` is about (`Prompt::about`), read as the person in a
    /// transaction of theirs that is always rolled back; `None` when it
    /// can't be read.
    async fn ask_about(
        &self,
        o: &Opened,
        ask: &crate::core::asks::Ask,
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
            about(&mut cx, ask.args.clone().unwrap_or(Value::Null)).await
        };
        let _ = tx.rollback().await;
        r.ok()
    }

    /// The stored chat ask `ask` was made in, if it was made in one: its
    /// run's, when that run is about a chat.
    async fn chat_of_ask(&self, ask: &crate::core::asks::Ask) -> Option<String> {
        let (owner, run) = (crate::core::cx::Owner(ask.owner.clone()), ask.run);
        let r = self
            .in_tx(&owner, |rows| {
                Box::pin(
                    async move { crate::core::runs::get(&rows, crate::core::cx::RunId(run)).await },
                )
            })
            .await
            .ok()
            .flatten()?;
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
    ) -> Result<String, Refused> {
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
                let (_, change, _) = self.prompt_of(&ask.feature, &ask.action).ok_or_else(bad)?;
                let call =
                    policy::scope_of(change.scope, ask.args.as_ref().unwrap_or(&Value::Null));
                let offer = policy::offer(change.scope, change.standing, &call).ok_or(Refused {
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
        use crate::core::kernel::Proof;
        let proof = match &o.ask_secret {
            Some(secret) => Proof::Secret(secret),
            None => Proof::Card(&o.owner),
        };
        let r = self.answer_choosing(&id, proof, answer, sent).await?;
        Ok(match r {
            Answered::Ran("done") => "Approved, and done.",
            Answered::Ran(_) => "Approved, but it could not be done.",
            Answered::Denied => "Declined.",
        }
        .into())
    }
}
