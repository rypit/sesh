//! Files under `chats/` changed: by the core, which writes every chat and
//! tells this place (specs/123), by hand, taken in by the folder check,
//! or finished by recovery; and the operator's rebuild of search
//! (specs/122 FR-018, FR-023). Each chat touched is read as it now
//! stands; its row follows it, its new messages go into search and those
//! that are gone leave it.

use super::parts::{self, Message, Who};
use super::{CHAT, POST, reference};
use futures_util::future::BoxFuture;
use serde_json::json;
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::index::Put;
use std::collections::BTreeSet;

pub fn changed<'a>(cx: &'a mut Cx<'_>, paths: Vec<String>) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        let chats: BTreeSet<(String, String)> =
            paths.iter().filter_map(|p| parts::chat_of(p)).collect();
        for (chat, day) in chats {
            follow(cx, &chat, &day).await?;
        }
        Ok(())
    })
}

/// The day a kept chat started, from its row; none for a chat not kept.
pub async fn started(cx: &Cx<'_>, chat: &str) -> Result<Option<String>, Refusal> {
    Ok(cx
        .rows
        .query_opt("SELECT started FROM chats_kept WHERE chat = $1", &[&chat])
        .await?
        .map(|r| r.get::<_, String>("started")))
}

/// One chat's row and items, as its directory now stands.
async fn follow(cx: &mut Cx<'_>, chat: &str, day: &str) -> Result<(), Refusal> {
    let dir = parts::dir(day, chat);
    let files = cx.folder()?.read_all(&dir).await?;
    let texts: Vec<&str> = files
        .iter()
        .filter(|(p, _)| p.ends_with(".md"))
        .map(|(_, t)| t.text.as_str())
        .collect();
    if texts.is_empty() {
        return forget(cx, chat).await;
    }
    let kept = parts::read_chat(texts.into_iter());
    cx.rows
        .execute(
            "INSERT INTO chats_kept (chat, started) VALUES ($1, $2) \
             ON CONFLICT (owner, chat) DO UPDATE SET started = $2",
            &[&chat, &day],
        )
        .await?;
    let mut before = 0;
    for kind in [CHAT, POST] {
        for r in cx.index.held_under(kind, &format!("{chat}#")).await? {
            if let Some((_, n)) = super::parse_ref(&r) {
                before = before.max(n);
            }
        }
    }
    // The core only adds messages: those past what search holds are new.
    // A chat that shrank (a hand edit) is put again whole.
    let new: Vec<usize> = if kept.messages.len() < before {
        (1..=kept.messages.len()).collect()
    } else {
        (before + 1..=kept.messages.len()).collect()
    };
    sync_index(cx, chat, &kept.zone, &kept.messages, &new, before).await
}

/// The index's view of one message: its kind, title and fields.
fn item(
    chat: &str,
    zone: &str,
    n: usize,
    m: &Message,
) -> (String, &'static str, String, serde_json::Value) {
    let kind = match m.who {
        Who::Post(_) => POST,
        _ => CHAT,
    };
    let (name, agent) = match &m.who {
        Who::Person => ("you".to_string(), String::new()),
        Who::Agent(a) => (a.clone(), a.clone()),
        Who::Post(c) => (c.clone(), String::new()),
    };
    let day = m.at.get(..10).unwrap_or(&m.at).to_string();
    // The moment as RFC 9557, from the heading's offset and the chat's
    // zone (specs/124 T020); the heading as it is when it doesn't read.
    let at = match sesh_gateway_core::chats::moment(&m.at, zone) {
        a if a.is_empty() => m.at.clone(),
        a => a,
    };
    (
        reference(chat, n),
        kind,
        format!("{name}, {day}"),
        match &m.who {
            Who::Post(called) => {
                json!({"who": m.who.word(), "agent": agent, "at": at, "called": called})
            }
            _ => json!({"who": m.who.word(), "agent": agent, "at": at}),
        },
    )
}

/// Puts `messages`' items whose number is in `changed`, and removes the
/// items of numbers past `messages` up to `before`.
pub async fn sync_index(
    cx: &Cx<'_>,
    chat: &str,
    zone: &str,
    messages: &[Message],
    changed: &[usize],
    before: usize,
) -> Result<(), Refusal> {
    for &n in changed {
        let Some(m) = messages.get(n - 1) else {
            continue;
        };
        let (r, kind, title, fields) = item(chat, zone, n, m);
        let other = if kind == CHAT { POST } else { CHAT };
        cx.index.remove(other, &r).await?;
        let mut body = m.text.clone();
        if body.trim().is_empty() {
            body = "(no words)".into();
        }
        cx.index
            .put(Put {
                kind,
                r#ref: &r,
                title: &title,
                fields,
                body: &body,
                ttl: None,
            })
            .await?;
    }
    for n in messages.len() + 1..=before {
        let r = reference(chat, n);
        cx.index.remove(CHAT, &r).await?;
        cx.index.remove(POST, &r).await?;
    }
    Ok(())
}

/// A chat's items and row, gone.
pub async fn forget(cx: &Cx<'_>, chat: &str) -> Result<(), Refusal> {
    for kind in [CHAT, POST] {
        for r in cx.index.held_under(kind, &format!("{chat}#")).await? {
            cx.index.remove(kind, &r).await?;
        }
    }
    cx.rows
        .execute("DELETE FROM chats_kept WHERE chat = $1", &[&chat])
        .await?;
    Ok(())
}
