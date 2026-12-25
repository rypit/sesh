//! Each hour: the chats the chat app no longer holds (specs/122 User
//! Story 4, FR-016, FR-017). The core is asked, as the owner, which kept
//! chats Open WebUI still holds; each one it says is gone is removed
//! from the folder (its directory, recorded as coming from the chat
//! app), from search and from the feature's rows. On any doubt nothing
//! is removed.

use super::parts;
use super::{CHAT, POST};
use futures_util::future::BoxFuture;
use sesh_gateway_core::chats::Held;
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::folders::{Edit, Kind};

pub fn housekeeping<'a>(cx: &'a mut Cx<'_>) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        check(cx).await?;
        Ok(())
    })
}

/// Removes the kept chats the chat app says are gone; how many.
pub async fn check(cx: &mut Cx<'_>) -> Result<usize, Refusal> {
    let kept: Vec<(String, String)> = cx
        .rows
        .query("SELECT chat, started FROM chats_kept ORDER BY chat", &[])
        .await?
        .iter()
        .map(|r| (r.get::<_, String>("chat"), r.get::<_, String>("started")))
        .collect();
    if kept.is_empty() {
        return Ok(0);
    }
    let ids: Vec<String> = kept.iter().map(|(c, _)| c.clone()).collect();
    let held = cx.chats()?.held(&ids).await;
    let gone: Vec<&(String, String)> = kept
        .iter()
        .zip(&held)
        .filter(|(_, (_, h))| *h == Held::Gone)
        .map(|(k, _)| k)
        .collect();
    for (chat, day) in &gone {
        remove(cx, chat, day).await?;
    }
    Ok(gone.len())
}

/// Removes one kept chat: its directory, its items and its row.
async fn remove(cx: &mut Cx<'_>, chat: &str, day: &str) -> Result<(), Refusal> {
    let dir = parts::dir(day, chat);
    let d = dir.clone();
    cx.folder()?
        .from_the_chat_app()
        .change(Kind::Removed, &[dir.as_str()], move |files| {
            let edits = files
                .keys()
                .filter(|p| p.starts_with(&d))
                .map(|p| Edit::remove(p.clone()))
                .collect();
            Ok((edits, ()))
        })
        .await?;
    forget(cx, chat).await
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
