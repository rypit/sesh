//! An ask, or a service's confirmation, is answered in the person's
//! signed-in chat (threat model F6; ADR 0068, ADR 0077): a press on its
//! card decides nothing by itself.
//!
//! - A press on an ask's card ([`Kernel::offer_answer`]), a
//!   confirmation's ([`Kernel::offer_confirm`]) or a plan's
//!   ([`Kernel::offer_plan`]) keeps what was pressed
//!   (yes, no, a standing rule and the person's choices; allow or don't)
//!   under a fresh one-use code, in memory only, and gives the card the
//!   words to send: a fixed line of the core's and the code. The card
//!   hands them to Open WebUI, which asks the person to confirm and sends
//!   them in their chat.
//! - The answer counts only when those words arrive through the chat
//!   relay, under Open WebUI's signed user header for the account linked
//!   to the owner ([`Kernel::answer_in_chat`]). A card's link, an ntfy
//!   alert or a leaked chat history decides nothing: whoever holds them
//!   has no signed session of the person's.
//! - A code is good once, for its ask or confirmation only, until that
//!   expires or ten minutes pass; a newer press on the same one replaces
//!   it. A restart forgets every code: the person presses again.
//! - Only the core's words and the code are sent: nothing of the call.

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
/// What starts the code in the words sent.
const MARK: &str = "[sesh answer ";

/// Answers pressed and not yet sent, by the hash of their code.
#[derive(Default)]
pub struct Offered(Mutex<HashMap<String, Offer>>);

struct Offer {
    owner: Owner,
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
    /// A plan's choices, one an item (specs/092).
    Plan {
        id: String,
        choices: Vec<crate::core::plans::Choice>,
    },
}

impl Pressed {
    /// What it is about: a newer press on the same one replaces it.
    fn about(&self) -> (&'static str, &str) {
        match self {
            Pressed::Ask { ask, .. } => ("ask", ask),
            Pressed::Confirm { id, .. } => ("confirm", id),
            Pressed::Plan { id, .. } => ("plan", id),
        }
    }
}

/// The core's line for each answer.
fn line(p: &Pressed) -> &'static str {
    let a = match p {
        Pressed::Confirm { allow: true, .. } => {
            return "My answer to the confirmation card: allow it.";
        }
        Pressed::Confirm { allow: false, .. } => {
            return "My answer to the confirmation card: don't allow it.";
        }
        Pressed::Plan { choices, .. } => {
            return if choices.contains(&crate::core::plans::Choice::May)
                || choices.contains(&crate::core::plans::Choice::Never)
            {
                "My answer to the plan card: save my choices."
            } else {
                "My answer to the plan card: ask me each time."
            };
        }
        Pressed::Ask { answer, .. } => answer,
    };
    match a {
        Answer::Yes => "My answer to the approval card: yes, do it.",
        Answer::No => "My answer to the approval card: no, don't.",
        Answer::AlwaysAllow(_) => {
            "My answer to the approval card: yes, and allow calls like it from now on."
        }
        Answer::AlwaysDeny(_) => {
            "My answer to the approval card: no, and decline calls like it from now on."
        }
    }
}

/// The code in a chat message, if it is an answer's words: they end with
/// the mark, 32 hexadecimal characters and `]`.
pub fn code_in(text: &str) -> Option<&str> {
    let t = text.trim();
    let at = t.rfind(MARK)?;
    let code = t[at + MARK.len()..].strip_suffix(']')?;
    (code.len() == 32
        && code
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)))
    .then_some(code)
}

/// Whether a chat message carries an answer's code: the relay never
/// passes one on to an agent.
pub fn is_answer(text: &str) -> bool {
    code_in(text).is_some()
}

/// What came of an answer sent in the chat: the core's words for the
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
    /// code until the chat sends it. The words for the chat.
    pub(in crate::core) fn offer_answer(
        &self,
        owner: &Owner,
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
        self.offer(owner, expires_at, what, "Approvals are unavailable.")
    }

    /// The person pressed allow (or don't) on confirmation `id`'s card:
    /// kept as an ask's answer is. The words for the chat.
    pub(in crate::core) fn offer_confirm(
        &self,
        owner: &Owner,
        id: &str,
        expires_at: i64,
        allow: bool,
    ) -> Result<String, Refused> {
        let what = Pressed::Confirm {
            id: id.to_string(),
            allow,
        };
        self.offer(owner, expires_at, what, "Confirmations are unavailable.")
    }

    /// The person pressed save (or skip) on plan `id`'s card: kept as an
    /// ask's answer is. The words for the chat.
    pub(in crate::core) fn offer_plan(
        &self,
        owner: &Owner,
        id: &str,
        expires_at: i64,
        choices: Vec<crate::core::plans::Choice>,
    ) -> Result<String, Refused> {
        let what = Pressed::Plan {
            id: id.to_string(),
            choices,
        };
        self.offer(owner, expires_at, what, "Plans are unavailable.")
    }

    fn offer(
        &self,
        owner: &Owner,
        expires_at: i64,
        what: Pressed,
        down: &str,
    ) -> Result<String, Refused> {
        let code = sesh_core::util::random_hex(16).map_err(|_| Refused {
            status: 503,
            message: down.into(),
        })?;
        let now = self.now();
        let words = format!("{} {MARK}{code}]", line(&what));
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
                what,
                expires: expires_at.min(now + OFFER_SECS),
            },
        );
        Ok(words)
    }

    /// A message `by` sent in their chat, signed in (the relay checked
    /// Open WebUI's signed header and the linked account): `None` if it
    /// carries no answer's code, else what came of the answer. The code
    /// is spent whatever comes of it.
    pub async fn answer_in_chat(&self, by: &Owner, text: &str) -> Option<Result<InChat, Refused>> {
        let code = code_in(text)?;
        let now = self.now();
        let offer = lock(&self.answers.0)
            .remove(&super::asks::sha256_hex(code))
            .filter(|o| o.expires > now && &o.owner == by);
        let Some(o) = offer else {
            let mut e = Entry::new(Who::Person, Logged::Refused);
            e.owner = Some(by.0.clone());
            e.reason = Some("an answer in the chat had a lapsed or unknown code".into());
            let _ = self.audit.write(&e).await;
            return Some(Err(Refused {
                status: 410,
                message: LAPSED.into(),
            }));
        };
        let (ask, answer, sent) = match o.what {
            Pressed::Ask { ask, answer, sent } => (ask, answer, sent),
            Pressed::Confirm { id, allow } => {
                return Some(
                    self.confirm_answer(by, &id, allow)
                        .await
                        .map(|said| InChat { said, card: None }),
                );
            }
            Pressed::Plan { id, choices } => {
                return Some(
                    self.plan_answer(by, &id, &choices)
                        .await
                        .map(|said| InChat { said, card: None }),
                );
            }
        };
        let r = self.answer_choosing(&ask, by, answer, &sent).await;
        Some(match r {
            Ok(Answered::Ran("done")) => Ok(InChat {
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
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_cores_words_with_a_whole_code_are_an_answer() {
        let c = "0123456789abcdef0123456789abcdef";
        assert_eq!(code_in(&format!("anything {MARK}{c}]")), Some(c));
        assert_eq!(code_in(&format!("  {MARK}{c}]\n")), Some(c));
        for not in [
            format!("{MARK}{c}"),
            format!("{MARK}{}]", &c[1..]),
            format!("{MARK}{}]", c.to_uppercase()),
            format!("{MARK}{c}] and more"),
            "yes".to_string(),
        ] {
            assert!(code_in(&not).is_none(), "{not}");
        }
    }
}
