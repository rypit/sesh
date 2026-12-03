//! Scheduled runs (specs/022 research R3, R5; ADR 0029): the gateway
//! starts one turn of the schedule's agent with the stored request,
//! keeps the reply as the task's result, and posts it into the chat the
//! person chose, acting as them. Nothing an agent or a runtime says
//! decides where a result goes or whether a run happens.

use super::store::{Kind, PausedWhy, Schedule, Status, Task};
use crate::Gateway;
use crate::audit::Entry;
use crate::webui_chats::{Error, Post};
use serde_json::json;
use sesh_core::util::Locked;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

/// What the gateway tells the agent before the stored request.
pub const SYSTEM: &str = "This is a scheduled request your owner set up and approved earlier. \
Nobody is in the chat right now: do what it asks, then reply with what your owner should read when they come back. \
If you ask for an approval, say what you asked for; they will decide later. \
If there is nothing worth telling them this time, call schedule.nothing() and reply in a few words.";

/// A scheduled run in progress for one agent.
#[derive(Debug, Clone, Default)]
pub struct Running {
    pub schedule: String,
    pub task: String,
    /// The agent called `schedule.nothing()` during this run.
    pub nothing: bool,
    /// A long task's piece, not a scheduled run (specs/023): the task's
    /// id; `schedule` and `task` are then empty.
    pub long_task: String,
    /// Which piece of the long task.
    pub piece: u32,
    /// The agent called `task.checkpoint` during this piece: its note.
    pub checkpoint: Option<String>,
    /// During this piece the agent tried to log in to this site, and no
    /// login is stored for it: the task waits for one (specs/023 R6).
    pub login: Option<String>,
}

/// Scheduled runs in progress, by agent: at most one per agent.
#[derive(Default)]
pub struct Runs {
    inner: Mutex<HashMap<String, Running>>,
    /// One scheduled run uses the model at a time (FR-014).
    pub one_at_a_time: tokio::sync::Mutex<()>,
}

impl Runs {
    pub fn begin(&self, agent: &str, schedule: &str, task: &str) {
        self.inner.locked().insert(
            agent.to_string(),
            Running {
                schedule: schedule.into(),
                task: task.into(),
                ..Running::default()
            },
        );
    }

    /// A piece of long task `long_task` begins for `agent` (specs/023).
    pub fn begin_piece(&self, agent: &str, long_task: &str, piece: u32) {
        self.inner.locked().insert(
            agent.to_string(),
            Running {
                long_task: long_task.into(),
                piece,
                ..Running::default()
            },
        );
    }

    /// Notes that `agent`'s piece needs a login for `site` that isn't
    /// stored; false if it has no piece in progress.
    pub fn needs_login(&self, agent: &str, site: &str) -> bool {
        match self.inner.locked().get_mut(agent) {
            Some(r) if !r.long_task.is_empty() => {
                r.login = Some(site.to_string());
                true
            }
            _ => false,
        }
    }

    /// Notes that `agent`'s piece isn't the task's last; false if it has
    /// no piece in progress.
    pub fn checkpoint(&self, agent: &str, note: &str) -> bool {
        match self.inner.locked().get_mut(agent) {
            Some(r) if !r.long_task.is_empty() => {
                r.checkpoint = Some(note.to_string());
                true
            }
            _ => false,
        }
    }

    /// The run of `agent` ends; returns it as it was.
    pub fn end(&self, agent: &str) -> Option<Running> {
        self.inner.locked().remove(agent)
    }

    /// The run in progress for `agent`, if any.
    pub fn of(&self, agent: &str) -> Option<Running> {
        self.inner.locked().get(agent).cloned()
    }

    /// Marks `agent`'s run as having nothing to report; false if it has
    /// no run in progress.
    pub fn nothing(&self, agent: &str) -> bool {
        match self.inner.locked().get_mut(agent) {
            Some(r) => {
                r.nothing = true;
                true
            }
            None => false,
        }
    }
}

/// How the gateway's own messages are told from the agent's (FR-019).
fn own(name: &str, text: &str) -> String {
    format!("**sesh** · {name}\n\n{text}")
}

/// A run's reply as it is posted: labelled with its schedule's name
/// (FR-017c), so several schedules can share a chat.
fn labelled(name: &str, text: &str, cut_short: bool) -> String {
    let cut = if cut_short {
        "\n\n*sesh: this run reached its time limit, so the reply above may be incomplete.*"
    } else {
        ""
    };
    format!("**{name}** · scheduled\n\n{text}{cut}")
}

/// Makes the owner's main chat with the schedule's agent, pins it and
/// records it.
async fn new_main(
    gw: &Gateway,
    owner: &str,
    agent: &str,
    key: &str,
    at: u64,
) -> Result<String, Error> {
    // The chat is named as the person knows the agent: by its display
    // name (specs/024 FR-003). The message's model stays the agent's id.
    let shown = gw
        .agents
        .get(agent)
        .map(|a| a.shown().to_string())
        .unwrap_or_else(|| agent.to_string());
    let first = Post {
        content: format!(
            "**sesh**\n\nThis is your main chat with {shown}. Results of its schedules are posted here, and you can reply to them."
        ),
        model: agent.to_string(),
        embeds: vec![],
        files: vec![],
        moves: None,
    };
    let chat = gw.webui.create(key, &shown, &first, at).await?;
    // Pinning is a convenience: the chat is still there without it.
    let _ = gw.webui.pin(key, &chat).await;
    gw.schedules
        .set_main_chat(owner, agent, &chat)
        .await
        .map_err(|_| Error::Unavailable("schedules unavailable".into()))?;
    Ok(chat)
}

/// Posts `post` for schedule `s`: into the chat the person chose, or
/// their main chat with the agent. A chat they deleted is replaced by
/// the main chat, with a line saying so (FR-017c). Returns the chat.
async fn post_for(gw: &Gateway, s: &Schedule, post: Post, at: u64) -> Result<String, Error> {
    let (chat, moved) = post_to(
        gw,
        (&s.owner, &s.agent, &s.chat_id),
        post,
        at,
        "\n\n*sesh: the chat this schedule posted to was deleted, so it posts here now.*",
    )
    .await?;
    if moved {
        // The person deleted that chat: from now on, the main chat.
        let _ = gw.schedules.set_chat(&s.owner, &s.id, "").await;
    }
    Ok(chat)
}

/// Posts `post` as `agent` into `owner`'s chat `chat`, or, when `chat`
/// is empty or was deleted, into their main chat with the agent (made if
/// need be). `moved_note` is added to a post that had to move. Returns
/// the chat it went to, and whether it moved.
pub(crate) async fn post_to(
    gw: &Gateway,
    (owner, agent, chat): (&str, &str, &str),
    mut post: Post,
    at: u64,
    moved_note: &str,
) -> Result<(String, bool), Error> {
    let key = gw.keys.chat(owner).ok_or(Error::KeyRefused)?;
    let mut own_chat = (!chat.is_empty()).then(|| chat.to_string());
    let mut moved = false;
    // The schedule's own chat, then the main chat, then a new main chat.
    for _ in 0..3 {
        let (chat, is_main) = match &own_chat {
            Some(c) => (c.clone(), false),
            None => {
                let known = gw
                    .schedules
                    .main_chat(owner, agent)
                    .await
                    .map_err(|_| Error::Unavailable("schedules unavailable".into()))?;
                match known {
                    Some(c) => (c, true),
                    None => (new_main(gw, owner, agent, &key, at).await?, true),
                }
            }
        };
        // Never in the middle of a turn of that chat (research R1).
        let _ = tokio::time::timeout(Duration::from_secs(120), gw.turns.chat_idle(&chat)).await;
        match gw.webui.add(&key, &chat, &post, at).await {
            Ok(_) => {
                let _ = gw.webui.mark_unread(&key, &chat).await;
                return Ok((chat, moved));
            }
            Err(Error::Gone) if !is_main => {
                own_chat = None;
                moved = true;
                post.content.push_str(moved_note);
            }
            Err(Error::Gone) => {
                // The main chat itself is gone: make it again.
                new_main(gw, owner, agent, &key, at).await?;
            }
            Err(e) => return Err(e),
        }
    }
    Err(Error::Unavailable("the chat kept disappearing".into()))
}

/// How many memories a scheduled run or a long task added, updated and
/// forgot, from its steps (specs/023): the changes that went through.
pub(crate) async fn memory_changes(
    gw: &Gateway,
    of: crate::task::store::Of<'_>,
) -> (u64, u64, u64) {
    let mut n = (0, 0, 0);
    let steps = gw.tasks.steps(of).await.unwrap_or_default();
    for s in steps
        .iter()
        .filter(|s| s.connector == "memory" && s.outcome == "ok")
    {
        match s.method.as_str() {
            "remember" if s.summary.contains("\"updated\"") => n.1 += 1,
            "remember" => n.0 += 1,
            "forget" => n.2 += 1,
            _ => {}
        }
    }
    n
}

/// The schedules card for `s`'s owner, showing `s` first (specs/034):
/// it goes on a message as an embed, never in its text.
async fn card(gw: &Gateway, s: &Schedule) -> Option<String> {
    crate::pages::schedules_card(gw, &s.owner, crate::pages::Focus::Schedule(&s.id)).await
}

/// What names `s`'s card on a message: it moves to the next post about
/// `s` right under it (specs/034 FR-017).
fn card_mark(s: &Schedule) -> Option<String> {
    crate::pages::Focus::Schedule(&s.id).mark()
}

/// Posts a message of the gateway's own for schedule `s`, with the
/// owner's schedules card under it (FR-023, specs/034); the card moves
/// off the message right above, if that one carries it (FR-017).
pub async fn note(gw: &Gateway, s: &Schedule, text: &str) -> Result<String, Error> {
    let post = Post {
        content: own(&s.name, text),
        model: s.agent.clone(),
        embeds: card(gw, s).await.into_iter().collect(),
        files: vec![],
        moves: card_mark(s),
    };
    post_for(gw, s, post, crate::approvals::now()).await
}

async fn audit(
    gw: &Gateway,
    s: &Schedule,
    task: &str,
    outcome: &'static str,
    reason: &str,
) -> bool {
    gw.audit
        .write(&Entry {
            agent: s.agent.clone(),
            execution: None,
            connector: Some("schedule".into()),
            method: Some("run".into()),
            // Ids only (ADR 0016): never the request or the result.
            args_summary: json!({"schedule": s.id, "task": task, "owner": s.owner}),
            outcome,
            reason: Some(reason.into()),
            call_id: Some(task.into()),
        })
        .await
        .is_ok()
}

/// Whether schedule `s` can run at all right now, or why it must pause:
/// its agent still exists with a runtime and the `schedule` connector,
/// and its owner is still linked with a chat key (spec "Edge Cases").
pub fn blocked(gw: &Gateway, s: &Schedule) -> Option<PausedWhy> {
    let agent_ok = gw.agents.get(&s.agent).is_some_and(|a| {
        a.owner == s.owner && a.runtime.is_some() && a.connectors.iter().any(|c| c == "schedule")
    });
    if !agent_ok {
        return Some(PausedWhy::AgentGone);
    }
    let linked = gw.users.get(&s.owner).is_some_and(|u| u.webui_id.is_some());
    if !linked || gw.keys.chat(&s.owner).is_none() {
        return Some(PausedWhy::Unlinked);
    }
    None
}

/// Runs schedule `s` once, for the time it was due: one turn of its
/// agent, recorded as a task. The result is left on the task for
/// [`post_pending`]. Returns the task as it ended.
pub async fn run_one(gw: &Gateway, s: &Schedule, due: u64) -> Task {
    let mut t = Task::new(&s.id, Kind::Run, due);
    let now = crate::approvals::now;
    t.started_at = Some(now());
    let fail = |mut t: Task, why: &str| {
        t.status = Status::Failed;
        t.ended_at = Some(crate::approvals::now());
        t.error = why.into();
        t
    };
    let Some(key) = gw.keys.runtime(&s.agent) else {
        let t = fail(t, "the gateway has no key for the agent's runtime");
        let _ = gw.schedules.save_task(&t).await;
        return t;
    };
    // Recorded before it starts: if it can't be, nothing runs (FR-011).
    if !audit(gw, s, &t.id, "attempted", "attempt").await {
        let t = fail(t, "the audit log is unavailable; nothing was run");
        let _ = gw.schedules.save_task(&t).await;
        return t;
    }
    t.status = Status::Running;
    if gw.schedules.save_task(&t).await.is_err() {
        let _ = audit(
            gw,
            s,
            &t.id,
            "failed",
            "run not started: schedules unavailable",
        )
        .await;
        return fail(t, "schedules unavailable");
    }
    // The run's approval requests become cards on its result (R5).
    let mut asked = gw.asked.subscribe();
    gw.runs.begin(&s.agent, &s.id, &t.id);
    let reply = crate::relay::run_turn(
        gw,
        &s.agent,
        &key,
        sesh_core::identity::Kind::ScheduledRun,
        SYSTEM,
        &s.request,
        Duration::from_secs(gw.settings.schedules.run_secs),
    )
    .await;
    let run = gw.runs.end(&s.agent).unwrap_or_default();
    gw.files.turns.end_run(&s.agent);
    while let Ok((agent, request)) = asked.try_recv() {
        if agent == s.agent && !t.requests.contains(&request) {
            t.requests.push(request);
        }
    }
    t.ended_at = Some(now());
    let text = reply.text.trim();
    (t.status, t.error) = match (&reply.error, reply.cut_short) {
        (Some(why), _) => (Status::Failed, why.clone()),
        (None, true) => (Status::CutShort, String::new()),
        (None, false) if run.nothing && t.requests.is_empty() => (Status::Nothing, String::new()),
        (None, false) if text.is_empty() => {
            (Status::Failed, "the agent replied with nothing".into())
        }
        (None, false) => (Status::Done, String::new()),
    };
    t.result = match t.status {
        Status::Done => Some(labelled(&s.name, text, false)),
        // What it produced so far is posted too (FR-013).
        Status::CutShort => Some(labelled(
            &s.name,
            if text.is_empty() {
                "(no reply yet)"
            } else {
                text
            },
            true,
        )),
        _ => None,
    };
    let (outcome, reason) = match t.status {
        Status::Failed => ("failed", format!("run failed: {}", t.error)),
        other => ("allowed", format!("run {}", other.as_str())),
    };
    let _ = audit(gw, s, &t.id, outcome, &reason).await;
    let _ = gw.schedules.save_task(&t).await;
    t
}

/// A content-free notification that something was posted for `s`
/// (FR-024, ADR 0016): the agent's name and a link to the chat.
async fn notify_posted(gw: &Gateway, s: &Schedule, chat: &str) {
    let _ = crate::notify::scheduled(gw, s, crate::notify::Scheduled::Result, chat).await;
}

/// Posts every result still waiting, the oldest first, so a chat reads in
/// order. A result that can't be posted stays where it is (FR-022).
/// Returns how many were posted.
pub async fn post_pending(gw: &Gateway) -> usize {
    let Ok(waiting) = gw.schedules.unposted().await else {
        return 0;
    };
    let mut posted = 0;
    for mut t in waiting {
        let Ok(s) = gw.schedules.by_id(&t.schedule).await else {
            continue;
        };
        let Some(text) = t.result.clone() else {
            continue;
        };
        // A card for each approval the run asked, bound to the owner's
        // own account and lasting as long as the request (R5).
        let mut embeds = vec![];
        if let Some(user) = gw.users.get(&s.owner).and_then(|u| u.webui_id) {
            for r in &t.requests {
                if let Ok(Some(req)) = gw.approvals.get(r).await
                    && req.state == "pending"
                {
                    let left = req.expires_at.saturating_sub(crate::approvals::now());
                    let (id, secret) =
                        gw.cards
                            .issue_lasting(r, &s.agent, &user, Duration::from_secs(left));
                    embeds.push(crate::relay::card_url(gw, &id, &secret));
                }
            }
        }
        // specs/024 R5: memories the run changed, from its recorded
        // steps: a note with the way in to the person's page.
        if let Some(note) = crate::pages::note_for(
            gw,
            &s.agent,
            memory_changes(gw, crate::task::store::Of::Run(&t.id)).await,
        )
        .await
        {
            embeds.push(note);
        }
        // specs/034: the schedules card, showing this schedule first.
        embeds.extend(card(gw, &s).await);
        let post = Post {
            content: text,
            model: s.agent.clone(),
            embeds,
            // specs/028 FR-009: the files the run handed over.
            files: crate::files::out::given(gw, &s.owner, crate::task::store::Of::Run(&t.id)).await,
            // specs/034 FR-017: the card moves here from right above.
            moves: card_mark(&s),
        };
        match post_for(gw, &s, post, crate::approvals::now()).await {
            Ok(chat) => {
                t.posted_at = Some(crate::approvals::now());
                // Posted: the text now lives in the chat only.
                let _ = gw.schedules.save_task(&t).await;
                notify_posted(gw, &s, &chat).await;
                posted += 1;
            }
            // Open WebUI is down, or the key was replaced: every later
            // result would fail the same way, and order matters.
            Err(e) => {
                tracing::warn!(schedule = %s.id, "a result is waiting to be posted: {e}");
                break;
            }
        }
    }
    posted
}

/// Tells the chat what became of approval requests a run asked, once
/// each is decided after the run ended (FR-009a).
pub async fn report_outcomes(gw: &Gateway) {
    let Ok(tasks) = gw.schedules.with_requests().await else {
        return;
    };
    for mut t in tasks {
        // The result, with its cards, goes first.
        if t.result.is_some() && t.posted_at.is_none() {
            continue;
        }
        let Ok(s) = gw.schedules.by_id(&t.schedule).await else {
            continue;
        };
        let mut left = vec![];
        for r in std::mem::take(&mut t.requests) {
            let said = match gw.approvals.get(&r).await {
                Ok(Some(req)) => {
                    let call = format!("{}.{}", req.connector, req.method);
                    match req.state.as_str() {
                        "pending" | "running" | "approved" => None,
                        // The gateway's own words for the outcome; never
                        // the call's arguments or its result.
                        "done" | "used" => Some(format!(
                            "You approved {call}. {}",
                            req.outcome_text.as_deref().unwrap_or("Done.")
                        )),
                        "denied" => Some(format!("You denied {call}; nothing was done.")),
                        _ => Some(format!(
                            "The request to run {call} expired; nothing was done."
                        )),
                    }
                }
                Ok(None) => Some(String::new()),
                Err(_) => None,
            };
            match said {
                None => left.push(r),
                Some(text) if text.is_empty() => {}
                Some(text) => {
                    if note(gw, &s, &text).await.is_err() {
                        left.push(r);
                    }
                }
            }
        }
        if left.len() != t.requests.len() || !left.is_empty() {
            t.requests = left;
        }
        let _ = gw.schedules.save_task(&t).await;
    }
}
