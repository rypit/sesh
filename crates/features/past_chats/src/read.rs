//! `past_chats.read` (specs/122 FR-013, contracts/chats.md): the messages
//! around a past chat's result, within a fixed size, as data. A chat the
//! owner does not keep is refused, whoever's it is.

use super::changed::started;
use super::parts::{self, Message};
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use sesh_gateway_core::cx::{Cx, Outcome, Refusal};
use sesh_gateway_core::declare::{Mark, Words};

/// Messages read on each side of the one asked for.
pub const AROUND: usize = 3;
/// The most characters of messages' text a read gives.
pub const MAX_CHARS: usize = 6000;

const NO_CHAT: Words = Words::new("There is no kept chat with that chat_id.");
const PAST_END: Words = Words::new("That chat has no message with that number.");

/// `read`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Read {
    /// As `read` gives it.
    #[schemars(length(min = 1, max = 64))]
    pub chat_id: String,
    /// As `read` gives it.
    #[schemars(range(min = 1, max = 100000))]
    pub from: u64,
}

fn shown(n: usize, zone: &str, m: &Message) -> Value {
    let marks: Vec<String> = m
        .marks
        .iter()
        .map(|k| match k {
            Mark::Card(Some(f)) => format!("card shown: {f}"),
            Mark::Card(None) => "card shown".into(),
            Mark::File(Some(f)) => format!("file attached: {f}"),
            Mark::File(None) => "file attached".into(),
            Mark::Cut => "cut: longer than sesh keeps".into(),
        })
        .collect();
    let who = match &m.who {
        parts::Who::Person => "you".to_string(),
        parts::Who::Agent(a) => a.clone(),
        parts::Who::Post(c) => format!("sesh, a run's post: {c}"),
    };
    // The moment as RFC 9557 (specs/124 T020).
    let at = match sesh_gateway_core::chats::moment(&m.at, zone) {
        a if a.is_empty() => m.at.clone(),
        a => a,
    };
    json!({"n": n, "who": who, "at": at, "text": m.text, "marks": marks})
}

pub fn read<'a>(cx: &'a mut Cx<'_>, args: Read) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let valid = args
            .chat_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-');
        let day = match valid {
            true => started(cx, &args.chat_id).await?,
            false => None,
        };
        let Some(day) = day else {
            return Err(Refusal::Invalid(NO_CHAT));
        };
        let dir = parts::dir(&day, &args.chat_id);
        let files = cx.folder()?.read_all(&dir).await?;
        let chat = parts::read_chat(
            files
                .iter()
                .filter(|(p, _)| p.ends_with(".md"))
                .map(|(_, t)| t.text.as_str()),
        );
        let from = args.from as usize;
        if from == 0 || from > chat.messages.len() {
            return Err(Refusal::Invalid(PAST_END));
        }
        let first = from.saturating_sub(AROUND).max(1);
        let last = (from + AROUND).min(chat.messages.len());
        // The message asked for first, then outward, within the size.
        let mut order = vec![from];
        for d in 1..=AROUND {
            if from > d && from - d >= first {
                order.push(from - d);
            }
            if from + d <= last {
                order.push(from + d);
            }
        }
        let mut room = MAX_CHARS;
        let mut kept: Vec<usize> = vec![];
        for n in order {
            let m = &chat.messages[n - 1];
            let size = m.text.chars().count();
            if !kept.is_empty() && size > room {
                continue;
            }
            room = room.saturating_sub(size);
            kept.push(n);
        }
        kept.sort_unstable();
        let mut messages: Vec<Value> = vec![];
        for &n in &kept {
            let mut m = chat.messages[n - 1].clone();
            if m.text.chars().count() > MAX_CHARS {
                m.text = m.text.chars().take(MAX_CHARS).collect();
                m.marks.push(Mark::Cut);
            }
            messages.push(shown(n, &chat.zone, &m));
        }
        let lo = kept.first().copied().unwrap_or(from);
        let hi = kept.last().copied().unwrap_or(from);
        Ok(Outcome::result(json!({
            "chat_id": args.chat_id,
            "messages": messages,
            "more_before": lo > 1,
            "more_after": hi < chat.messages.len(),
            "total": chat.messages.len(),
        })))
    })
}
