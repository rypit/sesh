//! Files under `chats/` changed without this feature (by hand, taken in
//! by the folder check, or finished by recovery), and the operator's
//! rebuild of search (specs/122 FR-018, FR-023): each chat touched is
//! read as it now stands, and its row and items follow it. Nothing
//! reaches the chat app.

use super::check::forget;
use super::keep::sync_index;
use super::parts;
use super::{CHAT, POST};
use futures_util::future::BoxFuture;
use sesh_gateway_core::cx::{Cx, Refusal};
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
    let all: Vec<usize> = (1..=kept.messages.len()).collect();
    sync_index(cx, chat, &kept.messages, &all, before).await
}
