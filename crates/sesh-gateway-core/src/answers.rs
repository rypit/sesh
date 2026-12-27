//! An ask, or a service's confirmation, is answered from the person's
//! signed-in chat app (threat model F6; ADR 0068, ADR 0077, ADR 0117): a
//! press on its card decides nothing by itself.
//!
//! - A press on an ask's card ([`Kernel::offer_answer`]) or a
//!   confirmation's ([`Kernel::offer_confirm`]) keeps what was pressed
//!   (yes, no, a standing rule and the person's choices; allow or don't)
//!   under a fresh one-use code, in memory only, and gives the card the
//!   code. The card hands it to the page that frames it (`sesh:answer`,
//!   specs/123 contracts/card-messages.md), which has no say in it.
//! - The answer counts only when the code comes back through the chat
//!   app's API, signed in as the owner ([`Kernel::answer_pressed`]). A
//!   card's link, an ntfy alert or a leaked page decides nothing: whoever
//!   holds them has no sign-in of the person's.
//! - A code is good once, for its ask or confirmation only, until that
//!   expires or ten minutes pass; a newer press on the same one replaces
//!   it. A restart forgets every code: the person presses again.
//! - Only the code is sent: nothing of the call.

use super::audit::{Entry, Outcome as Logged, Who};
use super::cards::CardLink;
use super::cx::Owner;
use super::kernel::{Answer, Answered, Kernel, Refused};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;

/// How long a pressed answer waits for the chat, at most.
pub const OFFER_SECS: i64 = 600;
/// The most answers waiting at once, across the install.
const MOST: usize = 1000;

/// Answers pressed and not yet sent, by the hash of their code.
#[derive(Default)]
pub struct Offered(Mutex<HashMap<String, Offer>>);

struct Offer {
    owner: Owner,
    /// The grant of the card it was pressed on: the page's frame of that
    /// card is drawn again once it is answered.
    card: String,
    what: Pressed,
    expires: i64,
}

/// What was pressed, and on what.
enum Pressed {
    /// An ask's answer, with what the card sent (the person's choices).
    Ask {
        ask: String,
        answer: Answer,
        sent: Value,
    },
    /// A service's confirmation: allow it, or don't.
    Confirm { id: String, allow: bool },
}

impl Pressed {
    /// What it is about: a newer press on the same one replaces it.
    fn about(&self) -> (&'static str, &str) {
        match self {
            Pressed::Ask { ask, .. } => ("ask", ask),
            Pressed::Confirm { id, .. } => ("confirm", id),
        }
    }
}

/// What came of an answer pressed: the core's words for the
/// reply, and the card the approved call now waits on, if any.
#[derive(Debug)]
pub struct InChat {
    pub said: &'static str,
    pub card: Option<CardLink>,
}

/// One answer for every code that isn't good.
pub const LAPSED: &str =
    "That answer has lapsed or isn't yours. Press the button on the approval card again.";

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Kernel {
    /// The person pressed `answer` on ask `id`'s card: kept under a new
    /// code until the person's page sends it back. The code.
    pub(crate) fn offer_answer(
        &self,
        owner: &Owner,
        card: &str,
        id: &str,
        expires_at: i64,
        answer: Answer,
        sent: &Value,
    ) -> Result<String, Refused> {
        let what = Pressed::Ask {
            ask: id.to_string(),
            answer,
            sent: sent.clone(),
        };
        self.offer(owner, card, expires_at, what, "Approvals are unavailable.")
    }

    /// The person pressed allow (or don't) on confirmation `id`'s card:
    /// kept as an ask's answer is. The code.
    pub(crate) fn offer_confirm(
        &self,
        owner: &Owner,
        card: &str,
        id: &str,
        expires_at: i64,
        allow: bool,
    ) -> Result<String, Refused> {
        let what = Pressed::Confirm {
            id: id.to_string(),
            allow,
        };
        self.offer(
            owner,
            card,
            expires_at,
            what,
            "Confirmations are unavailable.",
        )
    }

    fn offer(
        &self,
        owner: &Owner,
        card: &str,
        expires_at: i64,
        what: Pressed,
        down: &str,
    ) -> Result<String, Refused> {
        let code = sesh_core::util::random_hex(16).map_err(|_| Refused {
            status: 503,
            message: down.into(),
        })?;
        let now = self.now();
        let mut m = lock(&self.answers.0);
        m.retain(|_, o| o.expires > now && o.what.about() != what.about());
        if m.len() >= MOST {
            return Err(Refused {
                status: 429,
                message: "Too many answers are waiting; try again in a few minutes.".into(),
            });
        }
        m.insert(
            super::asks::sha256_hex(&code),
            Offer {
                owner: owner.clone(),
                card: card.to_string(),
                what,
                expires: expires_at.min(now + OFFER_SECS),
            },
        );
        Ok(code)
    }

    /// A press on a card, by its one-use code, sent by `by`'s own
    /// signed-in page (specs/123 FR-017): what came of it. The code is
    /// spent whatever comes of it; one that isn't `by`'s, spent or past
    /// its time decides nothing.
    pub async fn answer_pressed(&self, by: &Owner, code: &str) -> Result<InChat, Refused> {
        let now = self.now();
        let offer = lock(&self.answers.0)
            .remove(&super::asks::sha256_hex(code))
            .filter(|o| o.expires > now && &o.owner == by);
        let Some(o) = offer else {
            let mut e = Entry::new(Who::Person, Logged::Refused);
            e.owner = Some(by.0.clone());
            e.reason = Some("an answer in the chat had a lapsed or unknown code".into());
            self.audit.note(&e).await;
            return Err(Refused {
                status: 410,
                message: LAPSED.into(),
            });
        };
        let card = o.card.clone();
        let r = self.decide(by, o.what).await;
        // Whatever came of it, the card's state changed or stands: the
        // person's page draws it again (specs/123 contracts/app-api.md §6).
        self.chat_events
            .send(by, super::chats::events::Event::card(&card));
        r
    }

    async fn decide(&self, by: &Owner, what: Pressed) -> Result<InChat, Refused> {
        let (ask, answer, sent) = match what {
            Pressed::Ask { ask, answer, sent } => (ask, answer, sent),
            Pressed::Confirm { id, allow } => {
                return self
                    .confirm_answer(by, &id, allow)
                    .await
                    .map(|said| InChat { said, card: None });
            }
        };
        let r = self.answer_choosing(&ask, by, answer, &sent).await;
        match r {
            Ok(Answered::Ran(how)) if how == super::asks::Ending::Done.as_str() => Ok(InChat {
                said: "Approved, and done.",
                card: None,
            }),
            Ok(Answered::Ran(_)) => Ok(InChat {
                said: "Approved, but it could not be done.",
                card: None,
            }),
            Ok(Answered::Denied) => Ok(InChat {
                said: "Declined.",
                card: None,
            }),
            Ok(Answered::Waits(w)) => Ok(InChat {
                said: "Approved. It isn't done yet: there is one more thing to answer.",
                card: self.waits_link(by, &ask, &w).await,
            }),
            Err(e) => Err(e),
        }
    }
}
