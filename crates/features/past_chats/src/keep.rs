//! After a chat's turn: the chat kept (specs/122 User Story 2,
//! contracts/chats.md "keep"). The chat as the chat app sent it, with the
//! reply, is written over what the folder holds; a message that says the
//! same as before keeps the time it was first kept; only the parts whose
//! text changed are written, in one change; the index follows the
//! messages that changed and drops those that are gone.

use super::parts::{self, Chat, Message, Who};
use super::{CHAT, POST, reference};
use futures_util::future::BoxFuture;
use serde_json::json;
use sesh_gateway_core::cx::{Cx, Effect, Refusal};
use sesh_gateway_core::declare::{Said, TurnEnded, TurnKind};
use sesh_gateway_core::folders::{Edit, Kind};
use sesh_gateway_core::index::Put;

/// `t` as a day and a time of day in `tz`.
pub fn local(t: i64, tz: &jiff::tz::TimeZone) -> (String, String) {
    let z = jiff::Timestamp::from_second(t)
        .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
        .to_zoned_datetime(tz.clone());
    (
        z.strftime("%Y-%m-%d").to_string(),
        z.strftime("%H:%M").to_string(),
    )
}

/// The day a kept chat started, from its row; none for a chat not kept.
pub async fn started(cx: &Cx<'_>, chat: &str) -> Result<Option<String>, Refusal> {
    Ok(cx
        .rows
        .query_opt("SELECT started FROM chats_kept WHERE chat = $1", &[&chat])
        .await?
        .map(|r| r.get::<_, String>("started")))
}

pub fn after_turn<'a>(
    cx: &'a mut Cx<'_>,
    t: TurnEnded,
) -> BoxFuture<'a, Result<Vec<Effect>, Refusal>> {
    Box::pin(async move {
        match t.said {
            Some(said) if t.kind == TurnKind::Chat => {
                keep(cx, said).await?;
                Ok(vec![])
            }
            _ => Ok(vec![]),
        }
    })
}

/// The index's view of one message: its kind, title and fields.
fn item(chat: &str, n: usize, m: &Message) -> (String, &'static str, String, serde_json::Value) {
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
    (
        reference(chat, n),
        kind,
        format!("{name}, {day}"),
        match &m.who {
            Who::Post(called) => {
                json!({"who": m.who.word(), "agent": agent, "at": m.at, "called": called})
            }
            _ => json!({"who": m.who.word(), "agent": agent, "at": m.at}),
        },
    )
}

/// Puts `messages`' items whose number is in `changed`, and removes the
/// items of numbers past `messages` up to `before`.
pub async fn sync_index(
    cx: &Cx<'_>,
    chat: &str,
    messages: &[Message],
    changed: &[usize],
    before: usize,
) -> Result<(), Refusal> {
    for &n in changed {
        let Some(m) = messages.get(n - 1) else {
            continue;
        };
        let (r, kind, title, fields) = item(chat, n, m);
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

async fn keep(cx: &mut Cx<'_>, said: Said) -> Result<(), Refusal> {
    let tz = cx.time_zone();
    let (day, time) = local(cx.now, &tz);
    let now = format!("{day} {time}");
    let row = started(cx, &said.chat).await?;
    let started_day = row.clone().unwrap_or_else(|| day.clone());
    let dir = parts::dir(&started_day, &said.chat);
    let agent_name = cx
        .agent
        .as_ref()
        .map(|a| a.shown.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "agent".into());
    let new: Vec<Message> = said
        .messages
        .iter()
        .map(|m| Message {
            who: Who::of(&m.who, &agent_name),
            at: String::new(),
            text: parts::tidy(&m.text),
            marks: m.marks.clone(),
        })
        .collect();
    let (chat_id, agent_id, d) = (said.chat.clone(), said.agent.clone(), dir.clone());
    let (_, (messages, changed, before)) = cx
        .folder()?
        .change(Kind::Changed, &[dir.as_str()], move |files| {
            let old = parts::read_chat(
                files
                    .iter()
                    .filter(|(p, _)| p.starts_with(&d) && p.ends_with(".md"))
                    .map(|(_, t)| t.text.as_str()),
            );
            let mut messages = new;
            let mut changed = vec![];
            for (i, m) in messages.iter_mut().enumerate() {
                // The chat app may send a message back without the marks
                // it was kept with (a card shown under a reply): the same
                // words keep their marks and their time.
                if let Some(o) = old.messages.get(i)
                    && m.marks.is_empty()
                    && o.who.same_kind(&m.who)
                    && o.text == m.text
                {
                    m.marks = o.marks.clone();
                }
                match old.messages.get(i) {
                    Some(o) if o.same(m) => {
                        m.at = o.at.clone();
                        m.who = o.who.clone();
                    }
                    _ => {
                        m.at = now.clone();
                        changed.push(i + 1);
                    }
                }
            }
            let mut agents = old.agents.clone();
            if !agents.contains(&agent_id) {
                agents.push(agent_id);
            }
            let chat = Chat {
                agents,
                started: if old.started.is_empty() {
                    now.clone()
                } else {
                    old.started.clone()
                },
                changed: now.clone(),
                messages,
            };
            let texts = parts::write(&chat_id, &chat);
            let mut edits: Vec<Edit> = texts
                .iter()
                .enumerate()
                .map(|(i, t)| Edit::put(parts::part(&d, i + 1), t.clone()))
                .collect();
            for p in files.keys() {
                if p.starts_with(&d) && !edits.iter().any(|e| &e.path == p) {
                    edits.push(Edit::remove(p.clone()));
                }
            }
            Ok((edits, (chat.messages, changed, old.messages.len())))
        })
        .await?;
    if row.is_none() {
        cx.rows
            .execute(
                "INSERT INTO chats_kept (chat, started) VALUES ($1, $2) ON CONFLICT DO NOTHING",
                &[&said.chat, &started_day],
            )
            .await?;
    }
    sync_index(cx, &said.chat, &messages, &changed, before).await
}
