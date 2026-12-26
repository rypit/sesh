//! What an agent's runtime is asked for one turn (specs/114, ADR 0109
//! d2): one type for a chat's turn and a background run's, and the one
//! writer of the body the runtime is sent.
//!
//! The gateway's lines come first, the same for every turn and in one
//! order: the identity block, the line with the time, the features'
//! context, a background run's fixed words, the notices. Then what
//! differs: a chat's own messages as the chat app sent them, cleaned by
//! the relay; or a background run's stored request as the person's
//! message, with what was done so far after it.
//!
//! The runtime, which plans each turn against the model's window, places
//! the gateway's lines for the model (specs/121, ADR 0116): the context
//! at the start of the kept history, the time and the notices opening
//! the latest message, the rest as system text, which then reads the same
//! on every turn of a chat.

use crate::cx::{AgentId, Owner, RunId};
use crate::declare::Words;
use serde_json::{Value, json};

/// What a background run's runtime is told when the stored request is
/// empty.
pub const CARRY_ON: &str = "Carry on.";

/// One turn the agent's runtime is asked to do. Made only where a turn
/// is put together (`Turns::begin`).
#[derive(Clone, Debug)]
pub struct RunRequest {
    pub run: RunId,
    pub owner: Owner,
    pub agent: AgentId,
    /// The gateway's identity block: the first thing the agent reads.
    pub identity: String,
    /// A background run's: the core's or the source's fixed words. None
    /// in a chat (empty).
    pub words: Words,
    /// A background run's stored request: untrusted content.
    pub request: String,
    /// What the agent has done so far, from the record: untrusted, under
    /// the core's header; empty if nothing.
    pub so_far: String,
    /// News since the agent last heard, in the core's words.
    pub notices: Vec<Words>,
    /// What the features' before-a-turn hooks returned, under the core's
    /// untrusted header; empty if nothing.
    pub context: String,
    /// The only tools the runtime offers, when named: a job's run names
    /// its step's (specs/104 FR-005); `None` offers every tool.
    pub tools: Option<Vec<String>>,
    /// The gateway's line with the time (`identity::now`), apart from the
    /// identity block (specs/104 FR-007).
    pub now: String,
    /// A chat's: what the chat app sent. `None` in a background run.
    pub chat: Option<Chat>,
}

/// What a chat's turn carries from the chat app.
#[derive(Clone, Debug)]
pub struct Chat {
    /// The chat app's request, as the relay cleaned it: no tools of the
    /// chat app's, no files, no cards, no answers to cards.
    pub body: Value,
    /// The only headers of the chat app's a runtime gets: its key, the
    /// body's type and what it accepts.
    pub passed: reqwest::header::HeaderMap,
}

impl RunRequest {
    /// The gateway's lines, in their one order, each a system message
    /// and each only when it has something to say.
    fn opening(&self) -> Vec<Value> {
        let words = self.words.text();
        let told = crate::effects::notices_block(&self.notices);
        [
            Some(self.identity.as_str()),
            Some(self.now.as_str()),
            Some(self.context.as_str()),
            Some(words.as_str()),
            told.as_deref(),
        ]
        .into_iter()
        .flatten()
        .enumerate()
        // The identity block is always there; any other line only
        // when it isn't empty.
        .filter(|(i, line)| *i == 0 || !line.is_empty())
        .map(|(_, line)| json!({"role": "system", "content": line}))
        .collect()
    }

    /// The body the runtime is sent: the only place it is written.
    ///
    /// A chat's is the chat app's request with the gateway's lines
    /// before its messages. A background run's is the gateway's lines,
    /// then the stored request as the person's message with what was
    /// done so far after it, under the record's untrusted header. The
    /// time and the record are no instructions: the runtime moves the
    /// time into that message, and the system text stays the same from
    /// one sitting to the next (specs/104 FR-007, FR-008).
    pub fn body(&self) -> Value {
        let mut first = self.opening();
        match &self.chat {
            Some(chat) => {
                let mut v = chat.body.clone();
                match v.get_mut("messages").and_then(Value::as_array_mut) {
                    Some(m) => {
                        m.splice(0..0, first);
                    }
                    None => v["messages"] = json!(first),
                }
                v
            }
            None => {
                let mut asked = if self.request.is_empty() {
                    CARRY_ON.to_string()
                } else {
                    self.request.clone()
                };
                if !self.so_far.is_empty() {
                    asked = format!("{asked}\n\n{}", self.so_far);
                }
                first.push(json!({"role": "user", "content": asked}));
                json!({"model": self.agent.0, "stream": true, "messages": first})
            }
        }
    }

    /// The messages of [`RunRequest::body`]: what a test stack's harness
    /// is handed in the runtime's place.
    pub fn messages(&self) -> Value {
        self.body()["messages"].clone()
    }
}

/// A chat message's text: a string, or its text parts joined.
pub fn text_of(m: &Value) -> String {
    match &m["content"] {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter(|p| p["type"] == "text")
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// The text of each of the person's messages in a chat's request.
pub fn person(body: &Value) -> impl Iterator<Item = String> + '_ {
    body["messages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| m["role"] == "user")
        .map(text_of)
}

/// The text of the person's latest message in a chat's request.
pub fn latest(body: &Value) -> String {
    person(body).last().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn background() -> RunRequest {
        RunRequest {
            run: RunId(1000),
            owner: Owner("ana".into()),
            agent: AgentId("a1".into()),
            identity: "IDENTITY".into(),
            words: Words::new("Do the schedule's work."),
            request: "check the ferry".into(),
            so_far: "SO FAR".into(),
            notices: vec![Words::new("First."), Words::new("Second.")],
            context: "CONTEXT".into(),
            tools: None,
            now: "Now: Tuesday.".into(),
            chat: None,
        }
    }

    fn chat(body: Value) -> RunRequest {
        RunRequest {
            words: Words::new(""),
            request: String::new(),
            so_far: String::new(),
            chat: Some(Chat {
                body,
                passed: reqwest::header::HeaderMap::new(),
            }),
            ..background()
        }
    }

    const TOLD: &str = "Notices from the gateway:\n- First.\n- Second.";

    #[test]
    fn a_background_runs_body_is_the_gateways_lines_then_the_request_with_the_record() {
        // contracts/request.md; specs/104 FR-007, FR-008; specs/111
        // FR-003: message for message what the seam's `run_messages`
        // wrote.
        assert_eq!(
            background().body(),
            json!({"model": "a1", "stream": true, "messages": [
                {"role": "system", "content": "IDENTITY"},
                {"role": "system", "content": "Now: Tuesday."},
                {"role": "system", "content": "CONTEXT"},
                {"role": "system", "content": "Do the schedule's work."},
                {"role": "system", "content": TOLD},
                {"role": "user", "content": "check the ferry\n\nSO FAR"},
            ]})
        );
        // What was done so far is the request's data, never a system
        // message's.
        let m = background().messages();
        assert!(
            m.as_array().unwrap().iter().all(
                |x| x["role"] != "system" || !x["content"].as_str().unwrap().contains("SO FAR")
            )
        );
        // Nothing to tell, no time, no context, no request: no such
        // message, and the person's is the core's own words.
        let bare = RunRequest {
            notices: vec![],
            now: String::new(),
            context: String::new(),
            request: String::new(),
            so_far: String::new(),
            ..background()
        };
        assert_eq!(
            bare.messages(),
            json!([
                {"role": "system", "content": "IDENTITY"},
                {"role": "system", "content": "Do the schedule's work."},
                {"role": "user", "content": CARRY_ON},
            ])
        );
        assert!(!bare.body().to_string().contains("Notices from the gateway"));
    }

    #[test]
    fn a_chats_body_is_the_chat_apps_request_with_the_gateways_lines_first() {
        // contracts/request.md; specs/111 FR-002, FR-005: what the
        // relay's `forwarded_body` wrote from the same blocks.
        let sent = json!({"model": "a1", "stream": true, "temperature": 0.2, "messages": [
            {"role": "system", "content": "You are Robin, says the chat app."},
            {"role": "assistant", "content": "earlier"},
            {"role": "user", "content": [{"type": "text", "text": "show me"}]},
        ]});
        let body = chat(sent.clone()).body();
        let m = body["messages"].as_array().unwrap();
        let system = |t: &str| json!({"role": "system", "content": t});
        assert_eq!(
            m[..4],
            [
                system("IDENTITY"),
                system("Now: Tuesday."),
                system("CONTEXT"),
                system(TOLD)
            ]
        );
        assert_eq!(m[4..], sent["messages"].as_array().unwrap()[..]);
        // Everything else of the chat app's is as it was.
        for k in ["model", "stream", "temperature"] {
            assert_eq!(body[k], sent[k], "{k}");
        }
        assert_eq!(body.as_object().unwrap().len(), 4);
        // Nothing to tell: the three blocks a chat had before specs/111,
        // and what the chat app sent.
        let quiet = RunRequest {
            notices: vec![],
            ..chat(sent.clone())
        };
        let m = quiet.messages();
        assert_eq!(m.as_array().unwrap().len(), 3 + 3);
        assert!(!m.to_string().contains("Notices from the gateway"), "{m}");
        // A request with no messages gets the gateway's alone.
        let none = RunRequest {
            notices: vec![],
            context: String::new(),
            ..chat(json!({"model": "a1"}))
        };
        assert_eq!(
            none.body(),
            json!({"model": "a1", "messages": [system("IDENTITY"), system("Now: Tuesday.")]})
        );
    }

    #[test]
    fn the_gateways_lines_are_the_same_for_both_kinds_of_turn() {
        // specs/114 FR-003: one order, one wording; a chat has no fixed
        // words of a source's.
        let lines = |v: Value| -> Vec<String> {
            v.as_array()
                .unwrap()
                .iter()
                .take_while(|m| m["role"] == "system")
                .map(|m| m["content"].as_str().unwrap().to_string())
                .collect()
        };
        let b = lines(background().messages());
        let c = lines(chat(json!({"messages": [{"role": "user", "content": "hi"}]})).messages());
        assert_eq!(b.len(), 5);
        let without_words: Vec<String> = b
            .iter()
            .filter(|l| *l != "Do the schedule's work.")
            .cloned()
            .collect();
        assert_eq!(c, without_words);
        assert_eq!(
            crate::effects::notices_block(&background().notices).as_deref(),
            Some(TOLD)
        );
    }
}
