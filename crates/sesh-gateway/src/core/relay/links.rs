//! The links in a reply, checked on their way to the chat (specs/090,
//! ADR 0086): each field of each choice streams through its own
//! [`Stream`](crate::core::links::Stream), which holds back only a word
//! that may still become an address. Whatever is held goes out at the
//! choice's finish, or before the reply's end.

use crate::core::cx::{AgentId, Owner, RunId};
use crate::core::kernel::Kernel;
use crate::core::links::pages::{FIELDS, Pages, Streams};
use serde_json::{Map, Value, json};
use std::sync::Arc;

/// One streamed reply's check.
pub(super) struct Linked {
    kernel: Arc<Kernel>,
    run: RunId,
    pages: Pages,
    streams: Streams,
    /// The reply's own fields (`id`, `object`, `model`, `created`), for
    /// an event that only releases what was held.
    head: Map<String, Value>,
}

impl Linked {
    pub(super) fn new(kernel: Arc<Kernel>, owner: Owner, agent: AgentId, run: RunId) -> Linked {
        Linked {
            kernel,
            run,
            pages: Pages::new(owner, Some(agent), run),
            streams: Streams::default(),
            head: Map::new(),
        }
    }

    /// One reduced event, checked: what to send in its place (none, or
    /// one; before `[DONE]`, what was held comes first).
    pub(super) async fn event(&mut self, ev: Vec<u8>) -> Vec<Vec<u8>> {
        let text = String::from_utf8_lossy(&ev);
        let Some(payload) = text.strip_prefix("data: ") else {
            return vec![ev];
        };
        let payload = payload.trim_end();
        if payload == "[DONE]" {
            let mut out: Vec<Vec<u8>> = self.flush().await.into_iter().collect();
            out.push(ev);
            return out;
        }
        let Ok(Value::Object(mut v)) = serde_json::from_str::<Value>(payload) else {
            return vec![ev];
        };
        for k in ["id", "object", "model", "created"] {
            if let Some(x) = v.get(k) {
                self.head.insert(k.into(), x.clone());
            }
        }
        if let Some(Value::Array(choices)) = v.get_mut("choices") {
            for c in choices.iter_mut() {
                self.choice(c).await;
            }
        }
        vec![format!("data: {}\n\n", Value::Object(v)).into_bytes()]
    }

    async fn choice(&mut self, c: &mut Value) {
        let index = c["index"].as_i64().unwrap_or(0);
        let finished = c.get("finish_reason").is_some_and(|r| !r.is_null());
        let k = self.kernel.clone();
        let Some(delta) = c.get_mut("delta").and_then(Value::as_object_mut) else {
            return;
        };
        for field in FIELDS {
            let Some(Value::String(chunk)) = delta.get(field) else {
                continue;
            };
            // A choice past the most that are checked says nothing.
            let written = match self.streams.push(&k, self.run, index, field, chunk) {
                Some(pieces) => k.write_pieces(&mut self.pages, pieces).await,
                None => String::new(),
            };
            delta.insert(field.into(), json!(written));
        }
        if finished {
            for (_, field, pieces) in self.streams.finish(&k, self.run, Some(index)) {
                let rest = k.write_pieces(&mut self.pages, pieces).await;
                let had = delta
                    .get(field)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                delta.insert(field.into(), json!(had + &rest));
            }
        }
    }

    /// Whatever is still held, as one event of its own: at `[DONE]`, or
    /// where the reply ends without one.
    pub(super) async fn flush(&mut self) -> Option<Vec<u8>> {
        let k = self.kernel.clone();
        let mut choices: Vec<(i64, Map<String, Value>)> = Vec::new();
        for (index, field, pieces) in self.streams.finish(&k, self.run, None) {
            let text = k.write_pieces(&mut self.pages, pieces).await;
            match choices.iter_mut().find(|(i, _)| *i == index) {
                Some((_, d)) => {
                    d.insert(field.into(), json!(text));
                }
                None => {
                    let mut d = Map::new();
                    d.insert(field.into(), json!(text));
                    choices.push((index, d));
                }
            }
        }
        if choices.is_empty() {
            return None;
        }
        let mut v = self.head.clone();
        v.insert(
            "choices".into(),
            Value::Array(
                choices
                    .into_iter()
                    .map(|(i, d)| json!({"index": i, "delta": d}))
                    .collect(),
            ),
        );
        Some(format!("data: {}\n\n", Value::Object(v)).into_bytes())
    }
}

/// A whole reply (not streamed), checked: each choice's message.
pub(super) async fn whole(
    k: &Kernel,
    owner: &Owner,
    agent: &AgentId,
    run: RunId,
    mut out: Value,
) -> Value {
    let mut pages = Pages::new(owner.clone(), Some(agent.clone()), run);
    if let Some(Value::Array(choices)) = out.get_mut("choices") {
        for c in choices.iter_mut() {
            let Some(m) = c.get_mut("message").and_then(Value::as_object_mut) else {
                continue;
            };
            for field in FIELDS {
                if let Some(Value::String(t)) = m.get(field) {
                    let t = t.clone();
                    let checked = k.checked_reply(&mut pages, &t).await;
                    m.insert(field.into(), json!(checked));
                }
            }
        }
    }
    out
}

/// The person's own messages in a chat's request: the addresses they
/// wrote pass (FR-003).
pub(super) fn note_person(k: &Kernel, run: RunId, body: &[u8]) {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return;
    };
    for m in v["messages"].as_array().into_iter().flatten() {
        if m["role"] == "user" {
            k.reads.note(run.0, &super::text_of(m));
        }
    }
}
