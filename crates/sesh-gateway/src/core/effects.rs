//! Effects and notices (specs/037 contract §7; ADR 0043 d11, d13, d20).
//!
//! - A handler returns effects; the core delivers them. In an agent's
//!   run each becomes a [`Delivery`] on the run's row: a chat's are taken
//!   by the relay for the reply, a background run's ride on the message
//!   the core posts, or are dropped if it posts none. A card is added
//!   once per run, informing ones within [`Settings::per_reply`]
//!   (`kernel::Settings`). An informing effect never blocks and is never
//!   a reason to refuse (d20).
//! - The core adds to the result what it did, in its own fixed words
//!   ([`words`]); a feature supplies none of them.
//! - A notice is a line the core adds to an agent's next result in a
//!   run, or to the request that starts its next run, a chat's or a
//!   background run's ([`notices_block`]): an ask's outcome, a change a
//!   restart left unknown, or that the person took over a session and
//!   gave it back. Never what the person did.
//! - An ask is delivered as an effect (`Effect::Ask`, the card's place on
//!   the reply) and by a notification ([`NotifyAsks`]) that names who
//!   asks and that something waits, never an argument.
//! - Notifications go through [`Notifier`], the seam to ntfy. What one
//!   says is a closed set ([`Notification`]): nothing an agent wrote, no
//!   schedule's name, job's title, site, request or result can be in one.

use super::cx::{AgentId, Owner};
use super::declare::Words;
use super::kernel::{AskChannel, AskNote, ChannelDown};
use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// What a delivered effect is, as the relay or a post takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeliveryKind {
    /// A card of the feature.
    Show,
    /// A small card under the reply.
    Note,
    /// A file handed over.
    Attach,
    /// A session's live view.
    Session,
    /// A card where a login is typed (asking).
    Login,
    /// An approval's card (asking).
    Ask,
    /// The card where the person connects a feature's grant (asking).
    Connect,
    /// A service's own confirmation, on the core's card (asking).
    Confirm,
}

impl DeliveryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DeliveryKind::Show => "show",
            DeliveryKind::Note => "note",
            DeliveryKind::Attach => "attach",
            DeliveryKind::Session => "session",
            DeliveryKind::Login => "login",
            DeliveryKind::Ask => "ask",
            DeliveryKind::Connect => "connect",
            DeliveryKind::Confirm => "confirm",
        }
    }

    fn parse(s: &str) -> Option<DeliveryKind> {
        [
            DeliveryKind::Show,
            DeliveryKind::Note,
            DeliveryKind::Attach,
            DeliveryKind::Session,
            DeliveryKind::Login,
            DeliveryKind::Ask,
            DeliveryKind::Connect,
            DeliveryKind::Confirm,
        ]
        .into_iter()
        .find(|k| k.as_str() == s)
    }

    /// An asking effect: the work waits for the person.
    pub fn asks(self) -> bool {
        matches!(
            self,
            DeliveryKind::Login | DeliveryKind::Ask | DeliveryKind::Connect | DeliveryKind::Confirm
        )
    }
}

/// One effect as the core delivers it: a card of a feature, by its
/// declared id, a file reference's id, a session's id, a validated host
/// or an ask's id. Never content, never an address or a secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delivery {
    pub kind: DeliveryKind,
    pub feature: String,
    pub key: String,
}

impl Delivery {
    pub fn to_json(&self) -> Value {
        json!({"kind": self.kind.as_str(), "feature": self.feature, "key": self.key})
    }

    pub fn from_json(v: &Value) -> Option<Delivery> {
        Some(Delivery {
            kind: DeliveryKind::parse(v["kind"].as_str()?)?,
            feature: v["feature"].as_str()?.to_string(),
            key: v["key"].as_str()?.to_string(),
        })
    }

    /// A run's deliveries, as its row keeps them.
    pub fn list(v: &Value) -> Vec<Delivery> {
        v.as_array()
            .map(|a| a.iter().filter_map(Delivery::from_json).collect())
            .unwrap_or_default()
    }
}

/// The core's own words about what it did with a call's effects, and its
/// notices. A feature supplies none of these.
pub mod words {
    use super::Words;

    /// A card, in a chat's run.
    pub const SHOWN: Words =
        Words::new("Shown to the person with this reply. Don't describe or repeat it.");
    /// A card, in a background run: it rides on the result, if one is
    /// posted (d20).
    pub const SHOWN_WITH_RESULT: Words =
        Words::new("Shown to the person with this run's result, if it posts one.");
    /// The same card again in one run.
    pub const ALREADY_SHOWN: Words = Words::new("Already shown in this run; not shown again.");
    /// Past the per-reply limit.
    pub const TOO_MANY: Words =
        Words::new("Not shown: this reply already carries as many cards as it may.");
    /// Nowhere to deliver it.
    pub const DROPPED: Words = Words::new("Dropped: nobody is there.");
    /// A card the feature doesn't declare.
    pub const NOT_DECLARED: Words = Words::new("Not shown: no such card.");
    /// A file handed over.
    pub const ATTACHED: Words = Words::new("Handed to the person with this reply.");
    pub const ATTACHED_WITH_RESULT: Words =
        Words::new("Handed to the person with this run's result, if it posts one.");
    /// A notification.
    pub const NOTIFIED: Words = Words::new("The person was notified.");
    pub const NOT_NOTIFIED: Words = Words::new("The notification could not be sent.");
    /// A session opened.
    pub const SESSION: Words = Words::new("The person can watch this session.");
    /// An ask, and a login asked for.
    pub const ASKED: Words =
        Words::new("The person has been asked. Don't describe what they are shown.");
    pub const ASKED_LOGIN: &str =
        "The person has been asked for a login for {}. Don't describe what they are shown.";

    /// Notices: an ask's outcome, by its `feature.action`.
    pub const DONE: &str = "Your owner approved {}.{}, and it was done.";
    pub const NOT_DONE: &str = "Your owner approved {}.{}, but it could not be done.";
    pub const UNKNOWN: &str =
        "Your owner approved {}.{}, but whether it was done is unknown; check before trying again.";
    pub const WAITING: &str = "Your owner approved {}.{}; it is not done yet: they are now asked to connect their account or to confirm it at the service. Don't make the call again until you are told how that ended.";
    pub const DENIED: &str = "Your owner declined {}.{}; don't retry it.";
    pub const EXPIRED: &str =
        "Your request for {}.{} expired unanswered; making the call again asks again.";
    /// A session the person took over and gave back.
    pub const TOOK_OVER: &str = "Your owner took over the {} session and has given it back. Look again before you carry on.";
}

/// The heading of the notices' block.
pub(in crate::core) const NOTICES: &str = "Notices from the gateway:";

/// The notices' block of the request that starts a run, a chat's or a
/// background run's: the heading, then a line a notice, in order; none
/// when there is nothing to tell. The one definition both use
/// (specs/111 FR-003).
pub(in crate::core) fn notices_block(notices: &[Words]) -> Option<String> {
    if notices.is_empty() {
        return None;
    }
    let lines: Vec<String> = notices.iter().map(|w| format!("- {}", w.text())).collect();
    Some(format!("{NOTICES}\n{}", lines.join("\n")))
}

// ---------------------------------------------------------------------------
// Notifications

/// A notification: who it is for, and which of the core's fixed kinds.
/// Nothing in it is free text: the seam writes the words, naming an agent
/// by its display name from the agents file.
#[derive(Debug, Clone)]
pub enum Notification {
    /// An ask waits for the person: who asks, for which action, and the
    /// chat its card is in, if a stored one. Its link opens that chat,
    /// never the card: only the person, signed in there, answers it
    /// (threat model F6).
    Ask {
        owner: Owner,
        agent: AgentId,
        feature: &'static str,
        action: &'static str,
        ask: String,
        chat: Option<String>,
    },
    /// A background run's result was posted in this chat. `rings`: the
    /// person let what it is about notify them during their quiet hours
    /// (a schedule's own choice, `Posting::PostRinging`).
    Posted {
        owner: Owner,
        agent: AgentId,
        chat: String,
        rings: bool,
    },
    /// A feature's own fixed words (`Effect::Notify`).
    Said {
        owner: Owner,
        agent: Option<AgentId>,
        words: Words,
    },
    /// A feature's note was posted in this chat (`Cx::tell`): who it is
    /// about, and where; never what it says.
    Noted {
        owner: Owner,
        agent: AgentId,
        chat: String,
    },
}

impl Notification {
    /// Whose topic it goes to.
    pub fn owner(&self) -> &Owner {
        match self {
            Notification::Ask { owner, .. }
            | Notification::Posted { owner, .. }
            | Notification::Said { owner, .. }
            | Notification::Noted { owner, .. } => owner,
        }
    }
}

/// ntfy could not take a notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotifyDown;

/// The seam to the person's notification channel (ntfy): sends one
/// notification to its owner's own topic.
pub trait Notifier: Send + Sync {
    fn send<'a>(&'a self, n: &'a Notification) -> BoxFuture<'a, Result<(), NotifyDown>>;
}

/// The approval channel (`kernel::AskChannel`): an ask reaches its owner
/// by a notification naming who asks and for which action. The card is
/// the ask's effect, on the reply or the posted result.
pub struct NotifyAsks {
    notifier: Arc<dyn Notifier>,
}

impl NotifyAsks {
    pub fn new(notifier: Arc<dyn Notifier>) -> NotifyAsks {
        NotifyAsks { notifier }
    }
}

impl AskChannel for NotifyAsks {
    fn ask<'a>(&'a self, note: &'a AskNote) -> BoxFuture<'a, Result<(), ChannelDown>> {
        Box::pin(async move {
            let n = Notification::Ask {
                owner: note.owner.clone(),
                agent: note.agent.clone(),
                feature: note.feature,
                action: note.action,
                ask: note.id.clone(),
                chat: note.chat.clone(),
            };
            self.notifier.send(&n).await.map_err(|_| ChannelDown)
        })
    }
}

// ---------------------------------------------------------------------------
// Sessions' notices

/// Sessions the person took over and gave back, by agent, until the
/// agent's next result says so. Kept in memory: a restart forgets them,
/// as it ends the sessions.
#[derive(Default)]
pub struct Sessions {
    returned: Mutex<HashMap<String, Vec<&'static str>>>,
    /// The core's other notices for an agent: a credential card provided
    /// or declined.
    said: Mutex<HashMap<String, Vec<Words>>>,
}

impl Sessions {
    /// The person gave back `feature`'s session of `agent`.
    pub fn given_back(&self, agent: &AgentId, feature: &'static str) {
        let mut m = self.returned.lock().unwrap_or_else(|p| p.into_inner());
        let v = m.entry(agent.0.clone()).or_default();
        if !v.contains(&feature) {
            v.push(feature);
        }
    }

    /// A notice of the core's for `agent`'s next result.
    pub fn say(&self, agent: &str, w: Words) {
        let mut m = self.said.lock().unwrap_or_else(|p| p.into_inner());
        m.entry(agent.to_string()).or_default().push(w);
    }

    /// The notices for `agent`, once.
    pub fn take(&self, agent: &AgentId) -> Vec<Words> {
        let mut m = self.returned.lock().unwrap_or_else(|p| p.into_inner());
        let mut out: Vec<Words> = m
            .remove(&agent.0)
            .unwrap_or_default()
            .into_iter()
            .map(|f| {
                Words::fill(
                    words::TOOK_OVER,
                    vec![crate::core::cards::model::words::Slot::Words(Words::new(f))],
                )
            })
            .collect();
        drop(m);
        let mut said = self.said.lock().unwrap_or_else(|p| p.into_inner());
        out.extend(said.remove(&agent.0).unwrap_or_default());
        out
    }
}

// ---------------------------------------------------------------------------
// Delivery, in the kernel

use super::cx::{Effect, Outcome};
use super::data::Scope;
use super::kernel::Kernel;
use super::runs::Run;
use crate::core::cards::model::words::Slot;

/// A card's delivery key: its id, and `/<about>` when it is about one
/// thing (an id, or nothing).
pub(in crate::core) fn card_key(c: &super::cx::CardRef) -> String {
    let about = c
        .about
        .as_deref()
        .filter(|a| super::deferred::item_id(a) && !a.contains('/'));
    match about {
        Some(a) => format!("{}/{a}", c.card),
        None => c.card.to_string(),
    }
}

/// What became of one delivery.
pub(in crate::core) enum Added {
    New,
    Already,
    Full,
    Gone,
}

impl Kernel {
    /// Delivers an agent's outcome's effects to its run, and says in the
    /// core's words what was done with each (contract §7). Never fails
    /// the call: an informing effect is never a reason to refuse (d20).
    pub(in crate::core) async fn deliver(&self, run: &Run, feature: &str, o: &mut Outcome) {
        let cards: &[&str] = &self
            .registry
            .iter()
            .find(|f| f.id == feature)
            .map(|f| f.offers.cards.iter().map(|c| c.id).collect::<Vec<_>>())
            .unwrap_or_default();
        let shown = if run.is_chat() {
            words::SHOWN
        } else {
            words::SHOWN_WITH_RESULT
        };
        let mut opened: Vec<super::cx::SessionRef> = vec![];
        for e in std::mem::take(&mut o.effects) {
            let (kind, key, limited) = match &e {
                Effect::Show(c) => (DeliveryKind::Show, card_key(c), true),
                Effect::Note(c) => (DeliveryKind::Note, card_key(c), true),
                Effect::Attach(f) => (DeliveryKind::Attach, f.0.clone(), true),
                Effect::OpenSession(s) => (DeliveryKind::Session, s.0.clone(), true),
                Effect::NeedCredential(h) => (DeliveryKind::Login, h.as_str().to_string(), false),
                Effect::Ask(a) => (DeliveryKind::Ask, a.id.clone(), false),
                Effect::NeedGrant => (DeliveryKind::Connect, feature.to_string(), false),
                Effect::Confirm(id) => (DeliveryKind::Confirm, id.clone(), false),
                Effect::Notify(n) => {
                    let note = Notification::Said {
                        owner: run.owner.clone(),
                        agent: Some(run.agent.clone()),
                        words: n.words.clone(),
                    };
                    o.told.push(match self.notifier.send(&note).await {
                        Ok(()) => words::NOTIFIED,
                        Err(_) => words::NOT_NOTIFIED,
                    });
                    o.effects.push(e);
                    continue;
                }
            };
            let card_of = key.split('/').next().unwrap_or_default();
            if matches!(kind, DeliveryKind::Show | DeliveryKind::Note) && !cards.contains(&card_of)
            {
                o.told.push(words::NOT_DECLARED);
                continue;
            }
            let d = Delivery {
                kind,
                feature: feature.to_string(),
                key,
            };
            let added = self
                .add_delivery(run, &d, limited)
                .await
                .unwrap_or(Added::Gone);
            o.told.push(match (added, &e) {
                // A session's live view is shown once a run; each call
                // that drives it says nothing more of it.
                (Added::Already, Effect::OpenSession(_)) => {
                    o.effects.push(e);
                    continue;
                }
                // An ask's card went on the run when it was made.
                (Added::Already, Effect::Ask(_)) => {
                    o.effects.push(e);
                    continue;
                }
                // The call's own note says the person is asked to connect.
                (Added::New | Added::Already, Effect::NeedGrant | Effect::Confirm(_)) => {
                    o.effects.push(e);
                    continue;
                }
                (Added::Gone, _) => words::DROPPED,
                (Added::Already, _) => words::ALREADY_SHOWN,
                (Added::Full, _) => words::TOO_MANY,
                (Added::New, Effect::Attach(_)) if run.is_chat() => words::ATTACHED,
                (Added::New, Effect::Attach(_)) => words::ATTACHED_WITH_RESULT,
                (Added::New, Effect::OpenSession(s)) => {
                    opened.push(s.clone());
                    words::SESSION
                }
                (Added::New, Effect::NeedCredential(h)) => {
                    Words::fill(words::ASKED_LOGIN, vec![Slot::Host(h.clone())])
                }

                // The hold's note already says the person is asked.
                (Added::New, Effect::Ask(_)) => {
                    o.effects.push(e);
                    continue;
                }
                (Added::New, _) => shown.clone(),
            });
            o.effects.push(e);
        }
        for s in opened {
            self.session_started(run, feature, s).await;
        }
    }

    /// Adds `d` to the run's deliveries: once, and an informing one only
    /// within the per-reply limit; nothing once the run has ended.
    pub(in crate::core) async fn add_delivery(
        &self,
        run: &Run,
        d: &Delivery,
        limited: bool,
    ) -> Result<Added, super::data::Error> {
        let mut conn = self.pool.conn().await?;
        let tx = conn.begin(Scope::owner(run.owner.as_str())?).await?;
        let rows = tx.rows();
        let Some(r) = rows
            .query_opt(
                "SELECT state, effects::text AS effects FROM runs WHERE id = $1 FOR UPDATE",
                &[&run.id.0],
            )
            .await?
        else {
            return Ok(Added::Gone);
        };
        if r.get::<_, String>("state") != "running" {
            return Ok(Added::Gone);
        }
        let have = Delivery::list(
            &serde_json::from_str(&r.get::<_, String>("effects")).unwrap_or(Value::Null),
        );
        if have.contains(d) {
            return Ok(Added::Already);
        }
        if limited && have.iter().filter(|h| !h.kind.asks()).count() >= self.settings.per_reply {
            return Ok(Added::Full);
        }
        rows.execute(
            "UPDATE runs SET effects = effects || $2::text::jsonb WHERE id = $1",
            &[&run.id.0, &json!([d.to_json()]).to_string()],
        )
        .await?;
        tx.commit().await?;
        self.delivered.notify_waiters();
        Ok(Added::New)
    }

    /// The agent's notices: its asks settled since it last heard, and the
    /// sessions given back. Each is said once.
    pub(in crate::core) async fn notices(&self, owner: &Owner, agent: &AgentId) -> Vec<Words> {
        let now = self.now();
        let a = agent.0.clone();
        let settled = self
            .in_tx(owner, |rows| {
                Box::pin(async move { super::asks::take_settled(&rows, &a, now).await })
            })
            .await
            .unwrap_or_default();
        let mut out: Vec<Words> = settled
            .into_iter()
            .filter_map(|s| {
                let f = self.registry.iter().find(|f| f.id == s.feature)?;
                let a = f.offers.actions.iter().find(|a| a.id == s.action)?;
                let template = match (s.state.as_str(), s.outcome.as_deref()) {
                    ("done", Some("done")) => words::DONE,
                    ("done", Some("unknown")) => words::UNKNOWN,
                    ("done", Some("waiting")) => words::WAITING,
                    ("done", _) => words::NOT_DONE,
                    ("denied", _) => words::DENIED,
                    _ => words::EXPIRED,
                };
                Some(Words::fill(
                    template,
                    vec![Slot::Words(Words::new(f.id)), Slot::Words(Words::new(a.id))],
                ))
            })
            .collect();
        // Its changes a restart left unknown, said once (specs/105 FR-003).
        let a = agent.clone();
        let unknown = self
            .in_tx(owner, |rows| {
                Box::pin(async move { super::operations::take_unknown(&rows, &a).await })
            })
            .await
            .unwrap_or_default();
        out.extend(unknown.into_iter().filter_map(|(f, a)| {
            let f = self.registry.iter().find(|x| x.id == f)?;
            let a = f.offers.actions.iter().find(|x| x.id == a)?;
            Some(Words::fill(
                super::operations::UNKNOWN_OPERATION,
                vec![Slot::Words(Words::new(f.id)), Slot::Words(Words::new(a.id))],
            ))
        }));
        out.extend(self.sessions.take(agent));
        out
    }

    /// The person gave back a session of `feature` that `agent` had open:
    /// the agent's next result says so, and nothing of what they did.
    pub fn session_given_back(&self, agent: &AgentId, feature: &'static str) {
        self.sessions.given_back(agent, feature);
    }

    /// What a run has to deliver so far, in order: for the relay, every
    /// card of a chat's reply (contract §7).
    pub async fn deliveries(&self, owner: &Owner, run: super::cx::RunId) -> Vec<Delivery> {
        let found = self
            .in_tx(owner, |rows| {
                Box::pin(async move {
                    rows.query_opt(
                        "SELECT effects::text AS effects FROM runs WHERE id = $1",
                        &[&run.0],
                    )
                    .await
                })
            })
            .await
            .ok()
            .flatten();
        found
            .map(|r| {
                Delivery::list(
                    &serde_json::from_str(&r.get::<_, String>("effects")).unwrap_or(Value::Null),
                )
            })
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notices_block_is_a_heading_and_a_line_each_or_nothing() {
        // specs/111 FR-003, FR-005; data-model.md "The notices' block".
        assert_eq!(notices_block(&[]), None);
        assert_eq!(
            notices_block(&[Words::new("First."), Words::new("Second.")]).as_deref(),
            Some("Notices from the gateway:\n- First.\n- Second.")
        );
    }
}
