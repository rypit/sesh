//! A person's events (specs/123 contracts/app-api.md §6): what changed in
//! their chats, for each of their signed-in pages, and for nobody else.
//! In memory only: a page that connects again reloads what it shows.

use crate::cx::Owner;
use std::collections::HashMap;
use std::sync::Mutex;
use tokio::sync::broadcast;

/// One event: its name and its fields (never a message's words).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub name: &'static str,
    pub data: serde_json::Value,
}

impl Event {
    /// A message added to a chat.
    pub fn message(chat: &str, n: usize) -> Event {
        Event {
            name: "message",
            data: serde_json::json!({"chat": chat, "n": n}),
        }
    }

    /// A chat made, renamed or deleted.
    pub fn chat(id: &str, change: &'static str) -> Event {
        Event {
            name: "chat",
            data: serde_json::json!({"id": id, "change": change}),
        }
    }

    /// A card whose state changed: its frame reloads.
    pub fn card(id: &str) -> Event {
        Event {
            name: "card",
            data: serde_json::json!({"id": id}),
        }
    }
}

/// Each person's listeners.
#[derive(Default)]
pub struct Hub(Mutex<HashMap<String, broadcast::Sender<Event>>>);

impl Hub {
    /// A new listener for `owner`'s events only.
    pub fn listen(&self, owner: &Owner) -> broadcast::Receiver<Event> {
        let mut m = self.0.lock().unwrap_or_else(|p| p.into_inner());
        m.entry(owner.0.clone())
            .or_insert_with(|| broadcast::channel(64).0)
            .subscribe()
    }

    /// Tells `owner`'s listeners, if any.
    pub fn send(&self, owner: &Owner, e: Event) {
        let mut m = self.0.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(tx) = m.get(&owner.0) {
            if tx.send(e).is_err() {
                m.remove(&owner.0);
            }
        }
    }
}
