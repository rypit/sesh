//! The conformance walk's seed for this feature (specs/116): built for
//! its own tests and, behind the crate's `testing` feature, for the tests
//! of the crate that lists the features. Never part of a gateway.

use super::changed::sync_index;
use super::parts::{self, Chat, Message, Who};
use sesh_gateway_core::folders::{Edit, Kind};

/// One kept chat whose first message holds the mark, and its id for
/// `chat_id`.
pub(super) struct ChatsSeed;

pub(super) static SEED: ChatsSeed = ChatsSeed;

impl sesh_gateway_core::declare::Seed for ChatsSeed {
    fn seed<'a>(
        &'a self,
        cx: &'a mut sesh_gateway_core::cx::Cx<'_>,
        mark: &'a str,
    ) -> futures_util::future::BoxFuture<
        'a,
        Result<sesh_gateway_core::declare::Ids, sesh_gateway_core::cx::Refusal>,
    > {
        Box::pin(async move {
            let now = cx.at(cx.now);
            let day = now.day().to_string();
            let at = now.line(now.zone());
            let id = format!("seed-{}", cx.owner.as_str());
            let chat = Chat {
                agents: vec!["seed".into()],
                zone: now.zone().to_string(),
                started: now.rfc9557(),
                changed: now.rfc9557(),
                name: format!("Seeded {mark}"),
                main: false,
                messages: vec![Message {
                    who: Who::Person,
                    at,
                    text: format!("Seeded message {mark}"),
                    marks: vec![],
                }],
            };
            let dir = parts::dir(&day, &id);
            let texts = parts::write(&id, &chat);
            let edits: Vec<Edit> = texts
                .iter()
                .enumerate()
                .map(|(i, t)| Edit::put(parts::part(&dir, i + 1), t.clone()))
                .collect();
            cx.folder()?
                .change(Kind::Changed, &[dir.as_str()], move |_| Ok((edits, ())))
                .await?;
            cx.rows
                .execute(
                    "INSERT INTO chats_kept (chat, started) VALUES ($1, $2) ON CONFLICT DO NOTHING",
                    &[&id, &day],
                )
                .await?;
            sync_index(cx, &id, &chat.zone, &chat.messages, &[1], 0).await?;
            Ok(vec![("chat_id", id)])
        })
    }
}
