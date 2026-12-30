//! Each person's chats (specs/123, ADR 0117 d3): the core is the only
//! writer and reader of `chats/` in the person's folder, in spec 122's
//! layout ([`parts`]). It makes a chat, lists, opens, names and deletes
//! one, writes the person's message before a turn and the reply after it,
//! and a background run's result into the agent's main chat. A turn is
//! put together from these files and the new message alone, never from a
//! history a page sends.
//!
//! The place `chats/` is declared by the one feature that keeps past
//! chats (`Keeps::chats`): the core writes through it as the core, and
//! tells its place of every change, so the library's index follows the
//! files. A chat's id is sesh's own: 12 lowercase base32 characters.
//! Its times are written as the household's clock reads them (spec
//! 122); they reach the page as moments in UTC ([`moment`]).

pub mod events;
pub mod parts;

use crate::cx::{Actor, AgentId, Open, Owner, Refusal, RunId};
use crate::declare::{Feature, Words};
use crate::kernel::Kernel;
use futures_util::future::BoxFuture;
pub use parts::ROOT;
use parts::{Chat, Message};

const NOT_KEPT: Words = Words::new("This gateway keeps no chats.");
const MAIN: Words = Words::new("An agent's main chat can't be deleted.");

/// A chat as a list shows it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct ChatInfo {
    pub id: String,
    /// The agent's id.
    pub agent: String,
    pub name: String,
    pub main: bool,
    /// When it began and last changed, as times with their zones
    /// (RFC 9557, specs/124).
    pub began: String,
    pub last: String,
    /// Its directory under `chats/`.
    #[serde(skip)]
    pub dir: String,
    /// The zone its times were first written in (specs/124).
    #[serde(skip)]
    pub zone: String,
}

/// A new chat id: 12 random lowercase base32 characters.
pub fn new_id() -> String {
    const A: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
    sesh_core::util::random_bytes(12)
        .expect("the system's random source")
        .iter()
        .map(|b| A[(*b & 31) as usize] as char)
        .collect()
}

/// Whether `id` may be a chat's id: 1 to 64 letters, digits and `-`.
pub fn plain_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// A heading's time (`2026-12-25 09:14 -05:00`, with its zone's name
/// when it isn't the chat's `zone`), or a header's (RFC 9557), read by its
/// own offset alone (specs/124 contracts/folder-times.md).
pub fn at_of(text: &str, zone: &str) -> Option<sesh_core::time::At> {
    sesh_core::time::At::parse(text).or_else(|| sesh_core::time::At::read_line(text, zone, None))
}

/// [`at_of`] as RFC 9557, for the page; empty for one that can't be read.
pub fn moment(text: &str, zone: &str) -> String {
    at_of(text, zone).map(|a| a.rfc9557()).unwrap_or_default()
}

/// A stored time and its zone column as `/api` sends it (specs/124
/// contracts/app-api.md): RFC 9557, `2026-12-27T14:05:00-05:00[America/New_York]`;
/// UTC's when no zone was kept.
pub fn moment_of(secs: i64, zone_col: Option<&str>) -> String {
    zone_col
        .and_then(|z| sesh_core::time::At::of(secs, z))
        .unwrap_or_else(|| sesh_core::time::At::utc(secs))
        .rfc9557()
}

/// The work of one call, in the keeper's context as the core.
type Work<T> = for<'a, 'c> fn(&'a mut crate::cx::Cx<'c>, Args) -> BoxFuture<'a, Result<T, Refusal>>;

/// What a call is given.
#[derive(Clone, Default)]
pub struct Args {
    id: String,
    agent: String,
    name: String,
    main: bool,
    messages: Vec<Message>,
    person: bool,
}

impl Kernel {
    /// The feature that keeps past chats, whose place `chats/` the core
    /// writes through.
    fn keeper(&self) -> Result<&'static Feature, Refusal> {
        self.registry
            .iter()
            .copied()
            .find(|f| f.keeps.chats && f.keeps.folder.iter().any(|p| p.at == ROOT))
            .ok_or(Refusal::Invalid(NOT_KEPT))
    }

    async fn in_chats<T: Send + 'static>(
        &self,
        owner: &Owner,
        write: bool,
        work: Work<T>,
        args: Args,
    ) -> Result<T, Refusal> {
        let f = self.keeper()?;
        let actor = Actor::Core {
            owner: owner.clone(),
        };
        let open = if write {
            Open::kept(f, owner, &actor)
        } else {
            Open::read(f, owner, &actor)
        };
        Ok(self.with_cx(open, move |cx| work(cx, args)).await?)
    }

    /// The owner's chats: main chats first, then the newest.
    pub async fn chats(&self, owner: &Owner) -> Result<Vec<ChatInfo>, Refusal> {
        self.in_chats(owner, false, |cx, _| Box::pin(all(cx)), Args::default())
            .await
    }

    /// One of the owner's chats and its messages; none for an id that
    /// isn't theirs.
    pub async fn open_chat(
        &self,
        owner: &Owner,
        id: &str,
    ) -> Result<Option<(ChatInfo, Vec<Message>)>, Refusal> {
        if !plain_id(id) {
            return Ok(None);
        }
        let args = Args {
            id: id.into(),
            ..Args::default()
        };
        self.in_chats(owner, false, |cx, a| Box::pin(open(cx, a.id)), args)
            .await
    }

    /// A new chat of the owner's with `agent`, one of theirs.
    pub async fn new_chat(
        &self,
        owner: &Owner,
        agent: &AgentId,
        main: bool,
    ) -> Result<ChatInfo, Refusal> {
        self.owners_agent(owner, agent)?;
        let args = Args {
            id: new_id(),
            agent: agent.0.clone(),
            main,
            ..Args::default()
        };
        let made = self
            .in_chats(owner, true, |cx, a| Box::pin(make(cx, a)), args)
            .await?;
        self.chat_events
            .send(owner, events::Event::chat(&made.id, "made"));
        Ok(made)
    }

    /// The owner's chat `id` with `agent`, made with that id if there is
    /// none: a test stack's past chat, which the eval names (specs/122).
    pub(crate) async fn named_chat(
        &self,
        owner: &Owner,
        agent: &AgentId,
        id: &str,
    ) -> Result<ChatInfo, Refusal> {
        self.owners_agent(owner, agent)?;
        if let Some((info, _)) = self.open_chat(owner, id).await? {
            return Ok(info);
        }
        let args = Args {
            id: id.into(),
            agent: agent.0.clone(),
            ..Args::default()
        };
        let made = self
            .in_chats(owner, true, |cx, a| Box::pin(make(cx, a)), args)
            .await?;
        self.chat_events
            .send(owner, events::Event::chat(&made.id, "made"));
        Ok(made)
    }

    /// The owner's main chat with `agent`, made if there is none.
    pub async fn main_chat(&self, owner: &Owner, agent: &AgentId) -> Result<ChatInfo, Refusal> {
        let found = self
            .chats(owner)
            .await?
            .into_iter()
            .find(|c| c.main && c.agent == agent.0);
        match found {
            Some(c) => Ok(c),
            None => self.new_chat(owner, agent, true).await,
        }
    }

    /// Names one of the owner's chats, as they asked.
    pub async fn rename_chat(&self, owner: &Owner, id: &str, name: &str) -> Result<(), Refusal> {
        let args = Args {
            id: id.into(),
            name: parts::name(name),
            person: true,
            ..Args::default()
        };
        self.in_chats(owner, true, |cx, a| Box::pin(rename(cx, a)), args)
            .await?;
        self.chat_events
            .send(owner, events::Event::chat(id, "renamed"));
        Ok(())
    }

    /// Deletes one of the owner's chats, as they asked: its directory, in
    /// one change recorded as theirs. A main chat stays.
    pub async fn delete_chat(&self, owner: &Owner, id: &str) -> Result<(), Refusal> {
        let args = Args {
            id: id.into(),
            person: true,
            ..Args::default()
        };
        self.in_chats(owner, true, |cx, a| Box::pin(delete(cx, a)), args)
            .await?;
        // What its runs' sessions kept goes with it (specs/126 FR-005).
        self.sessions_of_chat_gone(owner, id).await;
        self.chat_events
            .send(owner, events::Event::chat(id, "deleted"));
        Ok(())
    }

    /// Adds `messages` to one of the owner's chats, timed now; the number
    /// of the last. `run`, if any, is the run the last one came from: its
    /// cards and files go with it when the chat is opened again.
    pub async fn chat_add(
        &self,
        owner: &Owner,
        id: &str,
        messages: Vec<Message>,
        run: Option<RunId>,
    ) -> Result<usize, Refusal> {
        let messages = messages
            .into_iter()
            .map(|mut m| {
                let (text, was) = parts::cut(&m.text);
                if was {
                    m.marks.push(crate::declare::Mark::Cut);
                }
                m.text = text;
                m
            })
            .collect();
        let args = Args {
            id: id.into(),
            messages,
            ..Args::default()
        };
        let n = self
            .in_chats(owner, true, |cx, a| Box::pin(add(cx, a)), args)
            .await?;
        if let Some(run) = run {
            self.chat_run(owner, id, n, run).await;
        }
        self.chat_events.send(owner, events::Event::message(id, n));
        Ok(n)
    }

    /// The run message `n` of a chat came from, if one did.
    pub async fn chat_runs(&self, owner: &Owner, id: &str) -> Vec<(usize, RunId)> {
        let got = async {
            let mut conn = self.pool.conn().await?;
            let tx = conn
                .begin(crate::data::Scope::owner(owner.as_str())?)
                .await?;
            tx.rows()
                .query(
                    "SELECT n, run FROM chat_runs WHERE chat = $1 ORDER BY n",
                    &[&id],
                )
                .await
        };
        got.await
            .map(|rows| {
                rows.iter()
                    .map(|r| (r.get::<_, i32>("n") as usize, RunId(r.get("run"))))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Records that sent files `files` came with message `n` of a chat.
    pub async fn chat_attach(&self, owner: &Owner, id: &str, n: usize, files: &[String]) {
        if files.is_empty() {
            return;
        }
        let n = n as i32;
        let done = async {
            let mut conn = self.pool.conn().await?;
            let tx = conn
                .begin(crate::data::Scope::owner(owner.as_str())?)
                .await?;
            for f in files {
                tx.rows()
                    .execute(
                        "INSERT INTO chat_files (owner, chat, n, file) VALUES ($1, $2, $3, $4) \
                         ON CONFLICT DO NOTHING",
                        &[&owner.0, &id, &n, f],
                    )
                    .await?;
            }
            tx.commit().await
        };
        if done.await.is_err() {
            tracing::warn!("a message's files could not be recorded");
        }
    }

    /// The sent files of a chat, oldest first, each with the number of
    /// the message it came with.
    pub async fn chat_files(&self, owner: &Owner, id: &str) -> Vec<(usize, String)> {
        let got = async {
            let mut conn = self.pool.conn().await?;
            let tx = conn
                .begin(crate::data::Scope::owner(owner.as_str())?)
                .await?;
            tx.rows()
                .query(
                    "SELECT n, file FROM chat_files WHERE chat = $1 ORDER BY n, file",
                    &[&id],
                )
                .await
        };
        got.await
            .map(|rows| {
                rows.iter()
                    .map(|r| (r.get::<_, i32>("n") as usize, r.get::<_, String>("file")))
                    .collect()
            })
            .unwrap_or_default()
    }

    async fn chat_run(&self, owner: &Owner, id: &str, n: usize, run: RunId) {
        let n = n as i32;
        let done = async {
            let mut conn = self.pool.conn().await?;
            let tx = conn
                .begin(crate::data::Scope::owner(owner.as_str())?)
                .await?;
            tx.rows()
                .execute(
                    "INSERT INTO chat_runs (owner, chat, n, run) VALUES ($1, $2, $3, $4) \
                     ON CONFLICT (owner, chat, n) DO UPDATE SET run = $4",
                    &[&owner.0, &id, &n, &run.0],
                )
                .await?;
            tx.commit().await
        };
        if done.await.is_err() {
            tracing::warn!("a chat's message lost the run it came from");
        }
    }

    /// Whether a chat's turn of `agent` is in progress.
    pub async fn chat_going(&self, owner: &Owner, agent: &AgentId) -> bool {
        let a = agent.0.clone();
        self.in_tx(owner, |rows| {
            Box::pin(async move {
                rows.query_one(
                    "SELECT EXISTS (SELECT 1 FROM runs WHERE agent = $1 AND started_by = 'chat' \
                     AND state = 'running') AS going",
                    &[&crate::data::AgentRef(&a)],
                )
                .await
            })
        })
        .await
        .map(|r| r.get::<_, bool>("going"))
        .unwrap_or(false)
    }

    /// The ids of the owner's chats whose words hold `words`, ignoring
    /// case.
    pub async fn chats_with(&self, owner: &Owner, words: &str) -> Vec<String> {
        let args = Args {
            name: words.to_lowercase(),
            ..Args::default()
        };
        self.in_chats(owner, false, |cx, a| Box::pin(holding(cx, a.name)), args)
            .await
            .unwrap_or_default()
    }

    /// Whether `agent` is one of `owner`'s agents: an agent of someone
    /// else's is not found, as one that doesn't exist.
    pub(crate) fn owners_agent(&self, owner: &Owner, agent: &AgentId) -> Result<(), Refusal> {
        match self.directory.agent(&agent.0) {
            Some(a) if a.owner == owner.0 => Ok(()),
            _ => Err(Refusal::NotFound),
        }
    }
}

/// Tells the keeper's place of `paths`, so its search follows them.
async fn follow(cx: &mut crate::cx::Cx<'_>, paths: Vec<String>) -> Result<(), Refusal> {
    let place = cx.feature().keeps.folder.iter().find(|p| p.at == ROOT);
    if let Some(changed) = place.and_then(|p| p.changed) {
        changed(cx, paths).await?;
    }
    Ok(())
}

/// Each chat directory under `chats/`, by id: its directory.
async fn dirs(cx: &crate::cx::Cx<'_>) -> Result<Vec<(String, String)>, Refusal> {
    let mut out: Vec<(String, String)> = vec![];
    for l in cx.folder()?.list(ROOT).await? {
        if let Some((id, day)) = parts::chat_of(&l.path)
            && !out.iter().any(|(i, _)| *i == id)
        {
            out.push((id.clone(), parts::dir(&day, &id)));
        }
    }
    Ok(out)
}

fn info(_cx: &crate::cx::Cx<'_>, id: &str, dir: &str, chat: &Chat) -> ChatInfo {
    ChatInfo {
        id: id.into(),
        agent: chat.agents.first().cloned().unwrap_or_default(),
        name: chat.name.clone(),
        main: chat.main,
        began: moment(&chat.started, &chat.zone),
        last: moment(&chat.changed, &chat.zone),
        dir: dir.into(),
        zone: chat.zone.clone(),
    }
}

async fn all(cx: &mut crate::cx::Cx<'_>) -> Result<Vec<ChatInfo>, Refusal> {
    let mut out = vec![];
    for (id, dir) in dirs(cx).await? {
        let first = cx.folder()?.read(&parts::part(&dir, 1)).await?;
        let Some(t) = first else { continue };
        let chat = parts::read_chat(std::iter::once(t.text.as_str()));
        out.push(info(cx, &id, &dir, &chat));
    }
    out.sort_by(|a, b| b.main.cmp(&a.main).then_with(|| b.last.cmp(&a.last)));
    Ok(out)
}

/// The chat `id` with every part read, and its directory.
async fn whole(cx: &crate::cx::Cx<'_>, id: &str) -> Result<Option<(String, Chat)>, Refusal> {
    let Some((_, dir)) = dirs(cx).await?.into_iter().find(|(i, _)| i == id) else {
        return Ok(None);
    };
    let parts = cx.folder()?.read_all(&dir).await?;
    let texts: Vec<&str> = parts
        .iter()
        .filter(|(p, _)| p.ends_with(".md"))
        .map(|(_, t)| t.text.as_str())
        .collect();
    Ok(Some((dir, parts::read_chat(texts.into_iter()))))
}

async fn open(
    cx: &mut crate::cx::Cx<'_>,
    id: String,
) -> Result<Option<(ChatInfo, Vec<Message>)>, Refusal> {
    Ok(whole(cx, &id)
        .await?
        .map(|(dir, chat)| (info(cx, &id, &dir, &chat), chat.messages)))
}

/// Writes `chat` whole into `dir`, taking out parts it no longer has;
/// the paths written. Recorded as the person's when `person`.
async fn put(
    cx: &mut crate::cx::Cx<'_>,
    id: &str,
    dir: &str,
    chat: Chat,
    person: bool,
) -> Result<Vec<String>, Refusal> {
    let texts = parts::write(id, &chat);
    let d = dir.to_string();
    let mut folder = cx.folder()?;
    if person {
        folder = folder.from_the_chat_app();
    }
    let (written, ()) = folder
        .change(crate::folders::Kind::Changed, &[dir], move |had| {
            let mut edits: Vec<crate::folders::Edit> = texts
                .iter()
                .enumerate()
                .map(|(i, t)| crate::folders::Edit::put(parts::part(&d, i + 1), t.clone()))
                .collect();
            for p in had.keys() {
                if !edits.iter().any(|e| &e.path == p) {
                    edits.push(crate::folders::Edit::remove(p.clone()));
                }
            }
            Ok((edits, ()))
        })
        .await?;
    Ok(written.into_iter().map(|(p, _)| p).collect())
}

async fn make(cx: &mut crate::cx::Cx<'_>, a: Args) -> Result<ChatInfo, Refusal> {
    // The chat is filed under the day it began where the person was.
    let now = cx.at(cx.now);
    let day = now.day().to_string();
    let dir = parts::dir(&day, &a.id);
    let chat = Chat {
        agents: vec![a.agent.clone()],
        zone: now.zone().to_string(),
        started: now.rfc9557(),
        changed: now.rfc9557(),
        name: if a.main {
            "Main chat".into()
        } else {
            String::new()
        },
        main: a.main,
        messages: vec![],
    };
    let paths = put(cx, &a.id, &dir, chat.clone(), false).await?;
    follow(cx, paths).await?;
    Ok(info(cx, &a.id, &dir, &chat))
}

async fn rename(cx: &mut crate::cx::Cx<'_>, a: Args) -> Result<(), Refusal> {
    let Some((dir, mut chat)) = whole(cx, &a.id).await? else {
        return Err(Refusal::NotFound);
    };
    chat.name = a.name;
    let paths = put(cx, &a.id, &dir, chat, a.person).await?;
    follow(cx, paths).await
}

async fn delete(cx: &mut crate::cx::Cx<'_>, a: Args) -> Result<(), Refusal> {
    let Some((dir, chat)) = whole(cx, &a.id).await? else {
        return Err(Refusal::NotFound);
    };
    if chat.main {
        return Err(Refusal::Conflict(MAIN));
    }
    let (written, ()) = cx
        .folder()?
        .from_the_chat_app()
        .change(crate::folders::Kind::Changed, &[dir.as_str()], |had| {
            Ok((
                had.keys()
                    .map(|p| crate::folders::Edit::remove(p.clone()))
                    .collect(),
                (),
            ))
        })
        .await?;
    follow(cx, written.into_iter().map(|(p, _)| p).collect()).await
}

async fn holding(cx: &mut crate::cx::Cx<'_>, words: String) -> Result<Vec<String>, Refusal> {
    let mut out = vec![];
    for (id, dir) in dirs(cx).await? {
        let parts = cx.folder()?.read_all(&dir).await?;
        if parts
            .values()
            .any(|t| t.text.to_lowercase().contains(&words))
        {
            out.push(id);
        }
    }
    Ok(out)
}

async fn add(cx: &mut crate::cx::Cx<'_>, a: Args) -> Result<usize, Refusal> {
    let Some((dir, mut chat)) = whole(cx, &a.id).await? else {
        return Err(Refusal::NotFound);
    };
    let now = cx.at(cx.now);
    if chat.zone.is_empty() {
        chat.zone = now.zone().to_string();
    }
    let heading = now.line(&chat.zone);
    for mut m in a.messages {
        m.at = heading.clone();
        m.text = parts::tidy(&m.text);
        if chat.name.is_empty() && m.who == parts::Who::Person && !m.text.is_empty() {
            chat.name = parts::name_from(&m.text);
        }
        chat.messages.push(m);
    }
    chat.changed = now.rfc9557();
    let n = chat.messages.len();
    let paths = put(cx, &a.id, &dir, chat, false).await?;
    follow(cx, paths).await?;
    Ok(n)
}

#[cfg(test)]
mod tests;
