//! A goal's or a schedule's plan of likely approvals, as the person sees
//! it (specs/092; `core/plans.rs`): the name they know it by, as outside
//! text, then one choice for each change the plan expects, the change in
//! its action's own words and its values as outside text. The choices and
//! their values are the core's. Answered once, and only in the person's
//! signed-in chat: a press gives the words to send there
//! (`core/answers.rs`; ADR 0077 d1).

use super::model::icon::Icon;
use super::model::words::{Line, Outside, Time, TimeStyle, Words};
use super::model::{Action, Block, Card, Pick, PickInput, Style, Target};
use super::{Opened, bad};
use crate::core::kernel::{Kernel, Refused};
use crate::core::plans::{Choice, NAMES};
use crate::core::policy::Scope;
use crate::core::runs::Background;

pub(in crate::core) const LABEL: Words = Words::new("Likely approvals");
pub(in crate::core) const ICON: Icon = Icon::VerifiedUser;

/// Where a plan stands, as its card shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::core) enum Stands {
    Pending,
    Answered,
    Expired,
}

/// One change the plan expects.
pub(in crate::core) struct ItemView {
    /// What the action does, in its own words.
    pub about: Words,
    /// Its values: outside text.
    pub scope: Scope,
}

/// What a plan's card is drawn from.
pub(in crate::core) struct View {
    pub kind: Background,
    /// The name the person knows it by: outside text; none once it is gone.
    pub name: Option<String>,
    pub items: Vec<ItemView>,
    pub stands: Stands,
    pub expires_at: i64,
}

fn values(mut l: Line, s: &Scope) -> Line {
    l = l.then(" For ");
    for (i, v) in s.values().flatten().enumerate() {
        if i > 0 {
            l = l.then(", ");
        }
        l = l.then(Outside::new(v, 300));
    }
    l
}

pub(in crate::core) fn draw(v: &View) -> Card {
    let (heading, may, never) = match v.kind {
        Background::Goal => (
            "What this goal will likely ask you",
            "Let this goal do it without asking",
            "Never in this goal",
        ),
        Background::Schedule => (
            "What this schedule will likely ask you",
            "Let this schedule do it without asking",
            "Never in this schedule",
        ),
    };
    let mut card = Card::new(ICON, LABEL).with(Block::Heading(Line::from(heading)));
    if let Some(name) = &v.name {
        card = card.with(Block::Quote(Outside::new(name, 100)));
    }
    let settled = |icon, said: &'static str| Block::State {
        icon,
        said: Line::from(said),
    };
    match v.stands {
        Stands::Answered => return card.with(settled(Icon::CheckCircle, "You chose.")),
        Stands::Expired => {
            return card.with(settled(
                Icon::Schedule,
                "This expired unanswered: everything asks as usual.",
            ));
        }
        Stands::Pending => {}
    }
    let n = v.items.len().min(NAMES.len());
    let picks = v.items[..n]
        .iter()
        .zip(NAMES)
        .map(|(item, name)| Pick {
            name,
            label: values(Line::from(item.about.clone()), &item.scope),
            input: PickInput::One(vec![
                ("may", Line::from(may), false),
                ("ask", Line::from("Ask me each time"), true),
                ("never", Line::from(never), false),
            ]),
        })
        .collect();
    let button = |verb, label: &'static str, style, collect| Action {
        verb,
        label: Words::new(label),
        style,
        target: Target::Post {
            path: "act",
            collect,
        },
    };
    card.with(Block::Pick(picks))
        .with(Block::Note(Line::from(
            "This is your agent's guess, not a promise: it may need fewer or others. Anything \
             you don't let it do here asks you as usual, and what you choose lasts only as long \
             as this one does.",
        )))
        .with(Block::Buttons {
            actions: vec![
                button("save", "Save my choices", Style::Main, &NAMES[..n]),
                button("skip", "Ask me each time", Style::Alt, &[]),
            ],
            expires: Some(Time::new(v.expires_at, TimeStyle::Relative)),
        })
}

impl Kernel {
    async fn plan_of(&self, o: &Opened) -> Result<crate::core::plans::Plan, Refused> {
        let id = o.about.as_deref().ok_or_else(bad)?;
        self.plan(&o.owner, id)
            .await
            .map_err(|_| Refused {
                status: 503,
                message: "This card is unavailable.".into(),
            })?
            .ok_or_else(bad)
    }

    pub(in crate::core) async fn plan_card(&self, o: &Opened) -> Result<Card, Refused> {
        let p = self.plan_of(o).await?;
        let kind = p.kind().ok_or_else(bad)?;
        let name = self
            .source_named(&o.owner, Self::person_of(o), &p.feature, kind, &p.source)
            .await;
        let items = p
            .items
            .iter()
            .filter_map(|i| {
                let (f, a) = i.action.split_once('.')?;
                let a = self
                    .registry
                    .iter()
                    .find(|x| x.id == f)?
                    .actions
                    .iter()
                    .find(|x| x.id == a)?;
                Some(ItemView {
                    about: a.about.clone(),
                    scope: i.scope.clone(),
                })
            })
            .collect();
        let stands = match p.state.as_str() {
            "answered" => Stands::Answered,
            "pending" if p.expires_at > self.now() => Stands::Pending,
            _ => Stands::Expired,
        };
        Ok(draw(&View {
            kind,
            name,
            items,
            stands,
            expires_at: p.expires_at,
        }))
    }

    /// A press on the card decides nothing: it gives the words the
    /// person sends in their signed-in chat, where the answer counts.
    pub(in crate::core) async fn plan_act(
        &self,
        o: &Opened,
        verb: &str,
        sent: &serde_json::Value,
    ) -> Result<super::Acted, Refused> {
        let p = self.plan_of(o).await?;
        let n = p.items.len().min(NAMES.len());
        let choices: Vec<Choice> = match verb {
            "save" => NAMES[..n]
                .iter()
                .map(|name| Choice::parse(sent[*name].as_str()))
                .collect(),
            "skip" => vec![Choice::Ask; n],
            _ => {
                return Err(Refused {
                    status: 400,
                    message: "This card has no such button.".into(),
                });
            }
        };
        if p.state != "pending" {
            return Err(Refused {
                status: 409,
                message: super::USED.into(),
            });
        }
        if p.expires_at <= self.now() {
            return Err(Refused {
                status: 410,
                message: "This has expired.".into(),
            });
        }
        let words = self.offer_plan(&o.owner, &p.id, p.expires_at, choices)?;
        Ok(super::Acted::Chat(words))
    }
}
