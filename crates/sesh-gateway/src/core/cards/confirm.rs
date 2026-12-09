//! A service's confirmation, as the person sees it (specs/039 FR-010b;
//! ADR 0045 d9): the service's own message as outside text, under the
//! core's heading and with the core's two buttons. The message is never
//! a label, a button or a link; the choices the service lists are never
//! drawn: sesh offers the two it sends. Answered once.

use super::model::icon::Icon;
use super::model::words::{Line, Outside, Slot, Time, TimeStyle, Words};
use super::model::{Action, Block, Card, Style, Target};
use super::{Opened, bad};
use crate::core::confirm::Confirmation;
use crate::core::kernel::{Kernel, Refused};
use crate::core::mcp_out::MESSAGE_MAX;

pub(in crate::core) const LABEL: Words = Words::new("Confirmation");
pub(in crate::core) const ICON: Icon = Icon::VerifiedUser;

/// Where a confirmation stands, as its card shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::core) enum Stands {
    Pending,
    Allowed,
    Denied,
    Expired,
}

/// What a confirmation's card is drawn from.
pub(in crate::core) struct View {
    /// The service's name, as the feature declares it.
    pub service: Words,
    /// What the agent's call does, in the action's own words.
    pub about: Words,
    /// The service's message: outside text.
    pub message: String,
    /// Allowing it allows the tool from now on (a read).
    pub always: bool,
    pub stands: Stands,
    pub expires_at: i64,
}

pub(in crate::core) fn draw(v: &View) -> Card {
    let card = Card::new(ICON, LABEL)
        .with(Block::Heading(Line::from(Words::fill(
            "{} asks you to confirm",
            vec![Slot::Words(v.service.clone())],
        ))))
        .with(Block::Note(
            Line::from("Your agent's call: ").then(v.about.clone()),
        ));
    let card = if v.message.is_empty() {
        card
    } else {
        card.with(Block::Quote(Outside::lines(&v.message, MESSAGE_MAX)))
    };
    let settled = |icon, said: &'static str| Block::State {
        icon,
        said: Line::from(said),
    };
    match v.stands {
        Stands::Allowed => card.with(settled(Icon::CheckCircle, "You allowed this.")),
        Stands::Denied => card.with(settled(Icon::Cancel, "You didn't allow this.")),
        Stands::Expired => card.with(settled(Icon::Schedule, "This expired unanswered.")),
        Stands::Pending => {
            let button = |verb, label: &'static str, style| Action {
                verb,
                label: Words::new(label),
                style,
                target: Target::Post {
                    path: "act",
                    collect: &[],
                },
            };
            card.with(Block::Buttons {
                actions: vec![
                    button(
                        "allow",
                        if v.always {
                            "Always allow"
                        } else {
                            "Allow once"
                        },
                        Style::Main,
                    ),
                    button("deny", "Don't allow", Style::Alt),
                ],
                expires: Some(Time::new(v.expires_at, TimeStyle::Relative)),
            })
        }
    }
}

impl Kernel {
    async fn confirm_of(&self, o: &Opened) -> Result<Confirmation, Refused> {
        let id = o.about.as_deref().ok_or_else(bad)?;
        self.confirmation(&o.owner, id)
            .await
            .map_err(|_| Refused {
                status: 503,
                message: "This card is unavailable.".into(),
            })?
            .ok_or_else(bad)
    }

    pub(in crate::core) async fn confirm_card(&self, o: &Opened) -> Result<Card, Refused> {
        let c = self.confirm_of(o).await?;
        let found = self
            .registry
            .iter()
            .find(|f| f.id == c.feature)
            .and_then(|f| Some((f.grant()?.1, f.actions.iter().find(|a| a.id == c.action)?)));
        let (g, a) = found.ok_or_else(bad)?;
        let stands = match c.status.as_str() {
            "allowed" => Stands::Allowed,
            "denied" => Stands::Denied,
            "pending" if c.expires_at > self.now() => Stands::Pending,
            _ => Stands::Expired,
        };
        Ok(draw(&View {
            service: g.service.clone(),
            about: a.about.clone(),
            always: c.choice() == crate::core::mcp_out::Choice::AllowTool,
            message: c.message,
            stands,
            expires_at: c.expires_at,
        }))
    }

    pub(in crate::core) async fn confirm_act(
        &self,
        o: &Opened,
        verb: &str,
    ) -> Result<String, Refused> {
        let allow = match verb {
            "allow" => true,
            "deny" => false,
            _ => {
                return Err(Refused {
                    status: 400,
                    message: "This card has no such button.".into(),
                });
            }
        };
        let c = self.confirm_of(o).await?;
        self.confirm_answer(&o.owner, &c.id, allow)
            .await
            .map(String::from)
    }
}
