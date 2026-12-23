//! The links in a reply, checked on their way out of the turn
//! (specs/090, ADR 0086; specs/114, ADR 0109 d4): each field of each
//! choice goes through its own [`Stream`](crate::core::links::Stream),
//! which holds back only a word that may still become an address.
//! Whatever is held goes out at the choice's finish, or as a last chunk
//! before the turn's end. Every reply is checked here and nowhere else:
//! streamed or whole, shown or kept.

use crate::core::cx::RunId;
use crate::core::kernel::Kernel;
use crate::core::links::pages::{FIELDS, Pages, Streams};
use crate::core::runs::Run;
use serde_json::{Map, Value, json};
use std::sync::Arc;

/// One reply's check.
pub(super) struct Linked {
    kernel: Arc<Kernel>,
    run: RunId,
    pages: Pages,
    streams: Streams,
    /// The reply's own fields (`id`, `object`, `model`, `created`), for
    /// a chunk that only releases what was held.
    head: Map<String, Value>,
}

impl Linked {
    pub(super) fn new(kernel: Arc<Kernel>, run: &Run) -> Linked {
        Linked {
            kernel,
            run: run.id,
            pages: Pages::new(run.owner.clone(), Some(run.agent.clone()), run.id),
            streams: Streams::default(),
            head: Map::new(),
        }
    }

    /// One reduced chunk, checked: the same chunk, each choice's text
    /// replaced by what may go now.
    pub(super) async fn chunk(&mut self, mut v: Value) -> Value {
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
        v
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
            // A piece that carries its choice's finish is the text's
            // end: judged with what was held, in one step, so a whole
            // reply is judged as a whole text is.
            let pieces = if finished {
                self.streams.end(&k, self.run, index, field, chunk)
            } else {
                self.streams.push(&k, self.run, index, field, chunk)
            };
            // A choice past the most that are checked says nothing.
            let written = match pieces {
                Some(pieces) => k.write_pieces(&mut self.pages, pieces).await,
                None => String::new(),
            };
            delta.insert(field.into(), json!(written));
        }
        if finished {
            // What a field this piece doesn't carry still held.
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

    /// Whatever is still held, as one chunk of its own: where the reply
    /// ends, with its marker or without.
    pub(super) async fn flush(&mut self) -> Option<Value> {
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
        Some(Value::Object(v))
    }
}
