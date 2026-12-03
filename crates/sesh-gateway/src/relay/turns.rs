//! Chat turns in progress (specs/022 research R4, R10). The relay holds a
//! [`Turn`] for the life of each chat it forwards, so the scheduler can
//! start a run only when nobody is waiting for a reply, post into a chat
//! only between its turns, and tell which stored chat an approval request
//! was asked in ("this chat").
//!
//! The chat's id comes from Open WebUI's `X-OpenWebUI-Chat-Id` header,
//! which isn't signed: it is only ever a hint. Before a chat is offered
//! or posted to, the gateway reads it with its owner's key
//! (`webui_chats.rs`), so an id from anywhere else reaches nothing.

use sesh_core::util::Locked;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

/// The header Open WebUI sends with a chat's id.
pub const CHAT_HEADER: &str = "x-openwebui-chat-id";

/// How many request-to-chat notes are kept; the oldest go first.
const NOTES_MAX: usize = 2048;

/// A stored chat's id from the header's value: none for a temporary chat
/// (`temporary:…`, never stored), or anything that isn't shaped like an id.
pub fn stored_chat(header: Option<&str>) -> Option<String> {
    let v = header?.trim();
    let ok =
        !v.is_empty() && v.len() <= 64 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    ok.then(|| v.to_string())
}

#[derive(Default)]
struct Inner {
    /// Turns in progress, by agent: each with its stored chat, if any.
    by_agent: HashMap<String, Vec<Option<String>>>,
    /// request id → the stored chat it was asked in.
    notes: HashMap<String, String>,
    order: VecDeque<String>,
    /// Titles of the tasks each agent started in its turn in progress
    /// (specs/023 R2), until the relay has said so in the reply.
    started: HashMap<String, Vec<String>>,
    /// Agents that asked, during their turn, for their owner's memories
    /// to be shown (specs/031 FR-008), until the relay has added the card.
    show: std::collections::HashSet<String>,
    /// Credential cards the gateway made during an agent's turn
    /// (specs/033 FR-001), until the turn ends.
    cards: HashMap<String, Vec<Card>>,
}

/// A credential card made in a turn.
struct Card {
    /// What is missing: a site's host, or `google`. One card for each.
    what: String,
    /// The gateway's words for it, for the agent ("the login for x.org").
    label: String,
    address: String,
    /// The relay has added it to the reply.
    sent: bool,
    /// What the person did with it, once they have.
    end: Option<CardEnd>,
    /// The agent has been told how it stands.
    told: bool,
}

/// What a person did with a credential card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardEnd {
    Saved,
    Declined,
}

/// The most credential cards one reply carries.
pub const CARDS_MAX: usize = 3;

impl Inner {
    fn count(&self) -> usize {
        self.by_agent.values().map(Vec::len).sum()
    }

    fn chat_busy(&self, chat: &str) -> bool {
        self.by_agent
            .values()
            .flatten()
            .any(|c| c.as_deref() == Some(chat))
    }
}

#[derive(Default)]
pub struct Turns {
    inner: Mutex<Inner>,
    /// Woken whenever a turn ends.
    ended: Notify,
    /// Woken whenever a credential card is made or the person answers one.
    carded: Notify,
}

/// One chat turn in progress; it ends when this is dropped.
pub struct Turn {
    turns: Arc<Turns>,
    agent: String,
    chat: Option<String>,
}

impl Drop for Turn {
    fn drop(&mut self) {
        {
            let mut g = self.turns.inner.locked();
            if let Some(v) = g.by_agent.get_mut(&self.agent) {
                if let Some(i) = v.iter().position(|c| *c == self.chat) {
                    v.swap_remove(i);
                }
                if v.is_empty() {
                    g.by_agent.remove(&self.agent);
                    // A reply that ended without saying so says nothing
                    // in a later one.
                    g.started.remove(&self.agent);
                    g.show.remove(&self.agent);
                    g.cards.remove(&self.agent);
                }
            }
        }
        self.turns.ended.notify_waiters();
    }
}

impl Turns {
    /// A turn of `agent` begins, in `chat` if it is a stored one.
    pub fn begin(self: &Arc<Self>, agent: &str, chat: Option<String>) -> Turn {
        self.inner
            .locked()
            .by_agent
            .entry(agent.to_string())
            .or_default()
            .push(chat.clone());
        Turn {
            turns: self.clone(),
            agent: agent.to_string(),
            chat,
        }
    }

    /// How many chat turns are in progress.
    pub fn in_progress(&self) -> usize {
        self.inner.locked().count()
    }

    /// Whether `agent` has a chat turn in progress.
    pub fn agent_busy(&self, agent: &str) -> bool {
        self.inner.locked().by_agent.contains_key(agent)
    }

    /// Whether `chat` has a turn in progress.
    pub fn chat_busy(&self, chat: &str) -> bool {
        self.inner.locked().chat_busy(chat)
    }

    async fn wait(&self, done: impl Fn(&Inner) -> bool) {
        loop {
            // Registered before the check, so a turn ending in between
            // still wakes this.
            let ended = self.ended.notified();
            tokio::pin!(ended);
            ended.as_mut().enable();
            if done(&self.inner.locked()) {
                return;
            }
            ended.await;
        }
    }

    /// Returns once no chat turn is in progress.
    pub async fn idle(&self) {
        self.wait(|i| i.count() == 0).await
    }

    /// Returns once `chat` has no turn in progress.
    pub async fn chat_idle(&self, chat: &str) {
        self.wait(|i| !i.chat_busy(chat)).await
    }

    /// The one stored chat `agent` has turns in progress in: none when it
    /// has no turn, only temporary chats, or two different chats at once.
    pub fn current_chat(&self, agent: &str) -> Option<String> {
        let g = self.inner.locked();
        let mut chats: Vec<&String> = g
            .by_agent
            .get(agent)
            .map(|v| v.iter().flatten().collect())
            .unwrap_or_default();
        chats.sort();
        chats.dedup();
        match chats.as_slice() {
            [chat] => Some((*chat).clone()),
            _ => None,
        }
    }

    /// `agent` just asked approval request `request`. If the agent has
    /// turns in progress in exactly one stored chat, the request is noted
    /// against it; with none, or with two different chats, nothing is
    /// noted, and "this chat" isn't offered.
    pub fn note_request(&self, agent: &str, request: &str) {
        let mut g = self.inner.locked();
        let mut chats: Vec<&String> = g
            .by_agent
            .get(agent)
            .map(|v| v.iter().flatten().collect())
            .unwrap_or_default();
        chats.sort();
        chats.dedup();
        let [chat] = chats.as_slice() else { return };
        let chat = (*chat).clone();
        if g.notes.insert(request.to_string(), chat).is_none() {
            g.order.push_back(request.to_string());
            while g.order.len() > NOTES_MAX {
                if let Some(old) = g.order.pop_front() {
                    g.notes.remove(&old);
                }
            }
        }
    }

    /// `agent` started a task with this title during its turn.
    pub fn note_started(&self, agent: &str, title: &str) {
        self.inner
            .locked()
            .started
            .entry(agent.to_string())
            .or_default()
            .push(title.to_string());
    }

    /// Whether a card for `what` may still be made in `agent`'s turn:
    /// none is noted for it yet, and the turn has room.
    pub fn wants_card(&self, agent: &str, what: &str) -> bool {
        let g = self.inner.locked();
        let noted = g.cards.get(agent);
        g.by_agent.contains_key(agent)
            && noted.is_none_or(|v| v.len() < CARDS_MAX && v.iter().all(|c| c.what != what))
    }

    /// Whether a card for `what` was made in `agent`'s turn.
    pub fn has_card(&self, agent: &str, what: &str) -> bool {
        self.inner
            .locked()
            .cards
            .get(agent)
            .is_some_and(|v| v.iter().any(|c| c.what == what))
    }

    /// What the person did with the card for `what` in `agent`'s turn,
    /// if they have answered it.
    pub fn card_end(&self, agent: &str, what: &str) -> Option<CardEnd> {
        self.inner
            .locked()
            .cards
            .get(agent)?
            .iter()
            .find(|c| c.what == what)?
            .end
    }

    /// A credential card for `what` was made in `agent`'s turn. `label`
    /// is the gateway's own name for what is missing.
    pub fn note_card(&self, agent: &str, what: &str, label: &str, address: &str) {
        self.inner
            .locked()
            .cards
            .entry(agent.to_string())
            .or_default()
            .push(Card {
                what: what.into(),
                label: label.into(),
                address: address.into(),
                sent: false,
                end: None,
                told: false,
            });
        self.carded.notify_waiters();
    }

    /// A card that asks nothing was made in `agent`'s turn (the list of
    /// the person's logins): the reply carries it, and no reply waits
    /// for it.
    pub fn show_card(&self, agent: &str, what: &str, address: &str) {
        self.inner
            .locked()
            .cards
            .entry(agent.to_string())
            .or_default()
            .push(Card {
                what: what.into(),
                label: String::new(),
                address: address.into(),
                sent: false,
                end: None,
                told: true,
            });
        self.carded.notify_waiters();
    }

    /// The cards made for `agent` that its reply doesn't carry yet.
    pub fn take_cards(&self, agent: &str) -> Vec<String> {
        let mut g = self.inner.locked();
        let Some(v) = g.cards.get_mut(agent) else {
            return vec![];
        };
        v.iter_mut()
            .filter(|c| !c.sent)
            .map(|c| {
                c.sent = true;
                c.address.clone()
            })
            .collect()
    }

    /// Resolves when a card is made or answered: the relay adds a new
    /// card to the reply at once, while the call's reply still waits.
    pub async fn card_news(&self) {
        self.carded.notified().await;
    }

    /// The person answered the card whose id is `id`. True when an
    /// agent's reply is still waiting to hear of it.
    pub fn settle_card(&self, id: &str, end: CardEnd) -> bool {
        let part = format!("/{id}#");
        let mut waited = false;
        for c in self.inner.locked().cards.values_mut().flatten() {
            if c.address.contains(&part) && c.end.is_none() {
                c.end = Some(end);
                waited = !c.told;
            }
        }
        self.carded.notify_waiters();
        waited
    }

    /// Waits up to `limit` for the person to answer the cards made in
    /// `agent`'s turn that it hasn't been told of. Each, by the
    /// gateway's name for it, with what the person did, if anything.
    /// Each is told once.
    pub async fn wait_cards(&self, agent: &str, limit: Duration) -> Vec<(String, Option<CardEnd>)> {
        let deadline = tokio::time::Instant::now() + limit;
        loop {
            let woken = self.carded.notified();
            tokio::pin!(woken);
            woken.as_mut().enable();
            {
                let mut g = self.inner.locked();
                let open: Vec<&mut Card> = g
                    .cards
                    .get_mut(agent)
                    .map(|v| v.iter_mut().filter(|c| !c.told).collect())
                    .unwrap_or_default();
                if open.iter().all(|c| c.end.is_some()) || tokio::time::Instant::now() >= deadline {
                    return open
                        .into_iter()
                        .map(|c| {
                            c.told = true;
                            (c.label.clone(), c.end)
                        })
                        .collect();
                }
            }
            let _ = tokio::time::timeout_at(deadline, woken).await;
        }
    }

    /// `agent` asked for its owner's memories card during its turn.
    pub fn note_show(&self, agent: &str) {
        self.inner.locked().show.insert(agent.to_string());
    }

    /// Whether `agent` asked for the card since the last call.
    pub fn take_show(&self, agent: &str) -> bool {
        self.inner.locked().show.remove(agent)
    }

    /// The titles noted for `agent` since the last call, for its reply.
    pub fn take_started(&self, agent: &str) -> Vec<String> {
        self.inner
            .locked()
            .started
            .remove(agent)
            .unwrap_or_default()
    }

    /// The stored chat `request` was asked in, if it was noted.
    pub fn chat_of_request(&self, request: &str) -> Option<String> {
        self.inner.locked().notes.get(request).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn only_a_stored_chats_id_is_taken_from_the_header() {
        let id = "00d7ee0b-769f-497b-a8cb-dc6a36f3e41e";
        assert_eq!(stored_chat(Some(id)).as_deref(), Some(id));
        assert_eq!(stored_chat(Some(&format!(" {id} "))).as_deref(), Some(id));
        for bad in [
            "temporary:SykJYZh1rEXYNhNMAAAD:1ce63c4f-e2e0-4639-9b8a-2c279f92a9b8",
            "local:abc",
            "",
            "../../admin",
            "a b",
            "a/b",
            &"x".repeat(65),
        ] {
            assert_eq!(stored_chat(Some(bad)), None, "{bad}");
        }
        assert_eq!(stored_chat(None), None);
    }

    #[test]
    fn turns_are_counted_until_they_are_dropped() {
        let t = Arc::new(Turns::default());
        assert_eq!(t.in_progress(), 0);
        let a = t.begin("anabot", Some("chat-1".into()));
        let b = t.begin("anabot", None);
        let c = t.begin("benbot", Some("chat-2".into()));
        assert_eq!(t.in_progress(), 3);
        assert!(t.agent_busy("anabot") && t.agent_busy("benbot") && !t.agent_busy("x"));
        assert!(t.chat_busy("chat-1") && t.chat_busy("chat-2") && !t.chat_busy("chat-3"));
        drop(a);
        assert!(!t.chat_busy("chat-1") && t.agent_busy("anabot"));
        drop(b);
        assert!(!t.agent_busy("anabot"));
        drop(c);
        assert_eq!(t.in_progress(), 0);
    }

    #[tokio::test]
    async fn idle_waits_for_every_turn_and_a_chat_only_for_its_own() {
        let t = Arc::new(Turns::default());
        // Nothing in progress: at once.
        tokio::time::timeout(Duration::from_millis(200), t.idle())
            .await
            .unwrap();
        let a = t.begin("anabot", Some("chat-1".into()));
        let b = t.begin("benbot", Some("chat-2".into()));
        assert!(
            tokio::time::timeout(Duration::from_millis(50), t.idle())
                .await
                .is_err()
        );
        assert!(
            tokio::time::timeout(Duration::from_millis(50), t.chat_idle("chat-1"))
                .await
                .is_err()
        );
        // Another chat's turn doesn't hold this chat.
        tokio::time::timeout(Duration::from_millis(200), t.chat_idle("chat-3"))
            .await
            .unwrap();
        let t2 = t.clone();
        let waiting = tokio::spawn(async move { t2.idle().await });
        let t3 = t.clone();
        let chat1 = tokio::spawn(async move { t3.chat_idle("chat-1").await });
        tokio::time::sleep(Duration::from_millis(20)).await;
        drop(a);
        tokio::time::timeout(Duration::from_millis(500), chat1)
            .await
            .unwrap()
            .unwrap();
        assert!(!waiting.is_finished(), "ben's turn is still going");
        drop(b);
        tokio::time::timeout(Duration::from_millis(500), waiting)
            .await
            .unwrap()
            .unwrap();
    }

    #[test]
    fn a_request_is_noted_against_the_one_chat_it_was_asked_in() {
        let t = Arc::new(Turns::default());
        // No turn in progress (a scheduled run, or MCP used directly).
        t.note_request("anabot", "r0");
        assert_eq!(t.chat_of_request("r0"), None);
        let a = t.begin("anabot", Some("chat-1".into()));
        let _other = t.begin("benbot", Some("chat-2".into()));
        t.note_request("anabot", "r1");
        assert_eq!(t.chat_of_request("r1").as_deref(), Some("chat-1"));
        assert_eq!(t.chat_of_request("r-unknown"), None);
        // The note outlives the turn: the person may decide later.
        drop(a);
        assert_eq!(t.chat_of_request("r1").as_deref(), Some("chat-1"));
        // A temporary chat: nothing to note.
        let _temp = t.begin("anabot", None);
        t.note_request("anabot", "r2");
        assert_eq!(t.chat_of_request("r2"), None);
        // Two different chats of the same agent at once: can't tell.
        let _c3 = t.begin("anabot", Some("chat-3".into()));
        let _c4 = t.begin("anabot", Some("chat-4".into()));
        t.note_request("anabot", "r3");
        assert_eq!(t.chat_of_request("r3"), None);
        // Asked again in a chat (a waiting request): the first note stays.
        t.note_request("benbot", "r1");
        assert_eq!(t.chat_of_request("r1").as_deref(), Some("chat-2"));
    }

    #[test]
    fn old_notes_are_dropped_first() {
        let t = Arc::new(Turns::default());
        let _a = t.begin("anabot", Some("chat-1".into()));
        for i in 0..NOTES_MAX + 10 {
            t.note_request("anabot", &format!("r{i}"));
        }
        assert_eq!(t.chat_of_request("r0"), None);
        assert_eq!(t.chat_of_request("r9"), None);
        assert!(t.chat_of_request("r10").is_some());
        assert!(t.chat_of_request(&format!("r{}", NOTES_MAX + 9)).is_some());
    }
}
