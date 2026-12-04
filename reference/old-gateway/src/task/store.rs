//! Long tasks and their steps (specs/023 data-model.md), in the gateway's
//! database. A task is found only with its owner, so a wrong owner reads
//! as missing. Steps hold content the agent read: they are reached only
//! through their task or run, and go when it does.

use sesh_core::util::Locked;
use std::sync::Mutex;

pub const TITLE_MAX: usize = 60;
pub const REQUEST_MAX: usize = 2000;
/// The most of a result or a `checkpoint` note kept with a step or task.
pub const SUMMARY_MAX: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Waiting for its next piece.
    Due,
    /// A piece is in progress.
    Running,
    /// Waiting for the person: an approval or a login.
    Waiting,
    Done,
    Failed,
    Cancelled,
    /// It reached its deadline or its limit of pieces.
    Expired,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Due => "due",
            State::Running => "running",
            State::Waiting => "waiting",
            State::Done => "done",
            State::Failed => "failed",
            State::Cancelled => "cancelled",
            State::Expired => "expired",
        }
    }

    fn parse(s: &str) -> State {
        match s {
            "due" => State::Due,
            "running" => State::Running,
            "waiting" => State::Waiting,
            "done" => State::Done,
            "cancelled" => State::Cancelled,
            "expired" => State::Expired,
            // An unreadable state never runs.
            _ => State::Failed,
        }
    }

    /// Still to be worked or waited on.
    pub fn live(self) -> bool {
        matches!(self, State::Due | State::Running | State::Waiting)
    }

    /// Whether a task may go from `self` to `to` (data-model.md, "State
    /// transitions"). Staying in a state is always allowed.
    fn may_become(self, to: State) -> bool {
        self == to
            || match (self, to) {
                (State::Due, State::Running) => true,
                (State::Running, State::Due | State::Waiting | State::Done) => true,
                (State::Waiting, State::Due) => true,
                (from, State::Cancelled | State::Expired | State::Failed) => from.live(),
                _ => false,
            }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LongTask {
    pub id: String,
    pub owner: String,
    pub agent: String,
    /// The stored chat of the turn that started it; empty for the
    /// owner's main chat with the agent.
    pub chat_id: String,
    pub title: String,
    pub request: String,
    pub state: State,
    /// `approval` or `login` while waiting, else empty.
    pub waiting_for: String,
    /// The approval request's id, or the site.
    pub waiting_ref: String,
    pub waiting_since: Option<u64>,
    /// Pieces started.
    pub pieces: u32,
    /// Pieces failed in a row.
    pub failures: u32,
    /// The agent's last `checkpoint` note. Untrusted.
    pub next: String,
    pub created_at: u64,
    pub deadline: u64,
    pub ended_at: Option<u64>,
    pub ended_by: String,
    /// Held only until posted.
    pub result: Option<String>,
    pub posted_at: Option<u64>,
}

impl LongTask {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: &str,
        owner: &str,
        agent: &str,
        chat: &str,
        title: &str,
        request: &str,
        now: u64,
        max_hours: u32,
    ) -> LongTask {
        LongTask {
            id: id.into(),
            owner: owner.into(),
            agent: agent.into(),
            chat_id: chat.into(),
            title: title.into(),
            request: request.into(),
            state: State::Due,
            waiting_for: String::new(),
            waiting_ref: String::new(),
            waiting_since: None,
            pieces: 0,
            failures: 0,
            next: String::new(),
            created_at: now,
            deadline: now + u64::from(max_hours) * 3600,
            ended_at: None,
            ended_by: String::new(),
            result: None,
            posted_at: None,
        }
    }

    /// Makes the task wait for the person.
    pub fn wait(&mut self, what: &str, reference: &str, now: u64) {
        self.state = State::Waiting;
        self.waiting_for = what.into();
        self.waiting_ref = reference.into();
        self.waiting_since = Some(now);
    }

    /// What it waited for is settled: due again.
    pub fn resume(&mut self) {
        self.state = State::Due;
        self.clear_wait();
    }

    /// Ends the task in `state`, by `by` (data-model.md `ended_by`).
    pub fn end(&mut self, state: State, by: &str, now: u64) {
        self.state = state;
        self.ended_by = by.into();
        self.ended_at = Some(now);
        self.clear_wait();
    }

    fn clear_wait(&mut self) {
        self.waiting_for.clear();
        self.waiting_ref.clear();
        self.waiting_since = None;
    }
}

/// One call a task's piece or a scheduled run made.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Step {
    pub id: i64,
    pub long_task: Option<String>,
    /// A scheduled run (a `tasks` row).
    pub run: Option<String>,
    pub piece: u32,
    pub at: u64,
    pub connector: String,
    pub method: String,
    /// `read` or `change`.
    pub effect: String,
    pub outcome: String,
    /// The method's reply shows the change took effect (ADR 0030).
    pub confirmed: bool,
    /// Of method and arguments, for a change.
    pub digest: String,
    /// Content: the start of what came back.
    pub summary: String,
}

/// Whose steps.
#[derive(Debug, Clone, Copy)]
pub enum Of<'a> {
    Task(&'a str),
    Run(&'a str),
}

#[derive(Debug, Clone, PartialEq)]
pub enum TaskError {
    /// No such task for this owner: missing, or someone else's.
    NotFound,
    /// The owner already has this many tasks in progress.
    Cap(u32),
    /// A field breaks its rule in data-model.md.
    Invalid(&'static str),
    /// The change isn't allowed from the task's state.
    State,
    Unavailable,
}

impl std::fmt::Display for TaskError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TaskError::NotFound => write!(f, "no such task"),
            TaskError::Cap(n) => {
                write!(
                    f,
                    "you already have {n} tasks in progress, the most allowed"
                )
            }
            TaskError::Invalid(what) => write!(f, "{what}"),
            TaskError::State => write!(f, "that can't be done to this task now"),
            TaskError::Unavailable => write!(f, "tasks are unavailable"),
        }
    }
}

type R<T> = Result<T, TaskError>;

fn check_new(t: &LongTask) -> R<()> {
    let n = t.title.chars().count();
    if n == 0 || n > TITLE_MAX {
        return Err(TaskError::Invalid("title must be 1-60 characters"));
    }
    let n = t.request.chars().count();
    if n == 0 || n > REQUEST_MAX {
        return Err(TaskError::Invalid("request must be 1-2000 characters"));
    }
    if t.owner.is_empty() || t.agent.is_empty() {
        return Err(TaskError::Invalid("a task has an owner and an agent"));
    }
    if t.state != State::Due || t.deadline <= t.created_at {
        return Err(TaskError::Invalid("a new task is due and has a deadline"));
    }
    Ok(())
}

fn cut(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// A task as it is stored: its note cut, and no result once posted.
fn stored(t: &LongTask) -> LongTask {
    let mut t = t.clone();
    t.next = cut(&t.next, SUMMARY_MAX);
    if t.posted_at.is_some() {
        t.result = None;
    }
    t
}

fn check_step(s: &Step) -> R<Step> {
    if s.long_task.is_some() == s.run.is_some() {
        return Err(TaskError::Invalid(
            "a step belongs to one task or one scheduled run",
        ));
    }
    let mut s = s.clone();
    s.summary = cut(&s.summary, SUMMARY_MAX);
    Ok(s)
}

#[derive(Default)]
pub struct Mem {
    tasks: Vec<LongTask>,
    steps: Vec<Step>,
}

pub enum Store {
    Postgres { db: crate::db::Db },
    Memory { mem: Mutex<Mem>, broken: bool },
}

const COLS: &str = "id, owner, agent, chat_id, title, request, state, waiting_for, waiting_ref, waiting_since, pieces, failures, next, created_at, deadline, ended_at, ended_by, result, posted_at";
const STEP_COLS: &str =
    "id, long_task, run, piece, at, connector, method, effect, outcome, confirmed, digest, summary";
const LIVE: &str = "('due', 'running', 'waiting')";

fn row_task(r: &tokio_postgres::Row) -> LongTask {
    let o = |i: usize| r.get::<_, Option<i64>>(i).map(|v| v as u64);
    LongTask {
        id: r.get(0),
        owner: r.get(1),
        agent: r.get(2),
        chat_id: r.get(3),
        title: r.get(4),
        request: r.get(5),
        state: State::parse(&r.get::<_, String>(6)),
        waiting_for: r.get(7),
        waiting_ref: r.get(8),
        waiting_since: o(9),
        pieces: r.get::<_, i32>(10) as u32,
        failures: r.get::<_, i32>(11) as u32,
        next: r.get(12),
        created_at: r.get::<_, i64>(13) as u64,
        deadline: r.get::<_, i64>(14) as u64,
        ended_at: o(15),
        ended_by: r.get(16),
        result: r.get(17),
        posted_at: o(18),
    }
}

fn row_step(r: &tokio_postgres::Row) -> Step {
    Step {
        id: r.get(0),
        long_task: r.get(1),
        run: r.get(2),
        piece: r.get::<_, i32>(3) as u32,
        at: r.get::<_, i64>(4) as u64,
        connector: r.get(5),
        method: r.get(6),
        effect: r.get(7),
        outcome: r.get(8),
        confirmed: r.get(9),
        digest: r.get(10),
        summary: r.get(11),
    }
}

impl Store {
    pub fn postgres(url: String) -> Self {
        Store::Postgres {
            db: crate::db::Db::new(url),
        }
    }

    pub fn memory() -> Self {
        Store::Memory {
            mem: Mutex::default(),
            broken: false,
        }
    }

    /// For tests: a store that fails every read and write.
    pub fn broken() -> Self {
        Store::Memory {
            mem: Mutex::default(),
            broken: true,
        }
    }

    async fn query(
        db: &crate::db::Db,
        sql: &str,
        params: &[&(dyn tokio_postgres::types::ToSql + Sync)],
    ) -> R<Vec<tokio_postgres::Row>> {
        let mut g = db.lock().await.map_err(|_| TaskError::Unavailable)?;
        let res = {
            let c = g.as_ref().expect("connected");
            c.query(sql, params).await
        };
        crate::db::Db::done(&mut g, res).map_err(|_| TaskError::Unavailable)
    }

    /// The memory store, unless it is the broken one.
    fn mem<'a>(mem: &'a Mutex<Mem>, broken: bool) -> R<std::sync::MutexGuard<'a, Mem>> {
        if broken {
            Err(TaskError::Unavailable)
        } else {
            Ok(mem.locked())
        }
    }

    async fn select(&self, pick: impl Fn(&LongTask) -> bool, sql_where: &str) -> R<Vec<LongTask>> {
        let mut out: Vec<LongTask> = match self {
            Store::Memory { mem, broken } => Self::mem(mem, *broken)?
                .tasks
                .iter()
                .filter(|t| pick(t))
                .cloned()
                .collect(),
            Store::Postgres { db } => Self::query(
                db,
                &format!("SELECT {COLS} FROM long_tasks WHERE {sql_where}"),
                &[],
            )
            .await?
            .iter()
            .map(row_task)
            .collect(),
        };
        out.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
        Ok(out)
    }

    /// Saves a new task, unless its owner already has `cap` in progress.
    pub async fn insert(&self, t: &LongTask, cap: u32) -> R<()> {
        check_new(t)?;
        match self {
            Store::Memory { mem, broken } => {
                let mut m = Self::mem(mem, *broken)?;
                let live = m
                    .tasks
                    .iter()
                    .filter(|x| x.owner == t.owner && x.state.live())
                    .count();
                if live >= cap as usize {
                    return Err(TaskError::Cap(cap));
                }
                m.tasks.push(t.clone());
                Ok(())
            }
            Store::Postgres { db } => {
                // One statement, so two starts at once can't both pass the cap.
                let rows = Self::query(
                    db,
                    &format!(
                        "INSERT INTO long_tasks (id, owner, agent, chat_id, title, request, state, created_at, deadline) \
                         SELECT $1, $2, $3, $4, $5, $6, 'due', $7, $8 \
                         WHERE (SELECT count(*) FROM long_tasks WHERE owner = $2 AND state IN {LIVE}) < $9 \
                         RETURNING id"
                    ),
                    &[
                        &t.id,
                        &t.owner,
                        &t.agent,
                        &t.chat_id,
                        &t.title,
                        &t.request,
                        &(t.created_at as i64),
                        &(t.deadline as i64),
                        &i64::from(cap),
                    ],
                )
                .await?;
                if rows.is_empty() {
                    return Err(TaskError::Cap(cap));
                }
                Ok(())
            }
        }
    }

    /// One of `owner`'s tasks, in any state.
    pub async fn get(&self, owner: &str, id: &str) -> R<LongTask> {
        let t = self.by_id(id).await?;
        if t.owner == owner {
            Ok(t)
        } else {
            Err(TaskError::NotFound)
        }
    }

    /// A task by its id alone: for the gateway's own work, never for a
    /// person's or an agent's request.
    pub async fn by_id(&self, id: &str) -> R<LongTask> {
        match self {
            Store::Memory { mem, broken } => Self::mem(mem, *broken)?
                .tasks
                .iter()
                .find(|t| t.id == id)
                .cloned()
                .ok_or(TaskError::NotFound),
            Store::Postgres { db } => Self::query(
                db,
                &format!("SELECT {COLS} FROM long_tasks WHERE id = $1"),
                &[&id],
            )
            .await?
            .first()
            .map(row_task)
            .ok_or(TaskError::NotFound),
        }
    }

    /// `owner`'s tasks, newest first: those in progress, or with `all`
    /// the ended ones too.
    pub async fn list(&self, owner: &str, all: bool) -> R<Vec<LongTask>> {
        let mut out: Vec<LongTask> = match self {
            Store::Memory { mem, broken } => Self::mem(mem, *broken)?
                .tasks
                .iter()
                .filter(|t| t.owner == owner && (all || t.state.live()))
                .cloned()
                .collect(),
            Store::Postgres { db } => {
                let live = if all {
                    String::new()
                } else {
                    format!(" AND state IN {LIVE}")
                };
                Self::query(
                    db,
                    &format!("SELECT {COLS} FROM long_tasks WHERE owner = $1{live}"),
                    &[&owner],
                )
                .await?
                .iter()
                .map(row_task)
                .collect()
            }
        };
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
        Ok(out)
    }

    /// Writes `t` as it now is, if it is still in state `from` and may go
    /// from there to its new state. Its owner, agent, chat, title and
    /// request are never written again.
    pub async fn save(&self, t: &LongTask, from: State) -> R<()> {
        if !from.may_become(t.state) || (t.state == State::Waiting) == t.waiting_for.is_empty() {
            return Err(TaskError::State);
        }
        let t = stored(t);
        match self {
            Store::Memory { mem, broken } => {
                let mut m = Self::mem(mem, *broken)?;
                let slot = m
                    .tasks
                    .iter_mut()
                    .find(|x| x.id == t.id)
                    .ok_or(TaskError::NotFound)?;
                if slot.state != from {
                    return Err(TaskError::State);
                }
                *slot = LongTask {
                    owner: slot.owner.clone(),
                    agent: slot.agent.clone(),
                    chat_id: slot.chat_id.clone(),
                    title: slot.title.clone(),
                    request: slot.request.clone(),
                    created_at: slot.created_at,
                    ..t
                };
                Ok(())
            }
            Store::Postgres { db } => {
                let o = |v: Option<u64>| v.map(|v| v as i64);
                let rows = Self::query(
                    db,
                    "UPDATE long_tasks SET state = $3, waiting_for = $4, waiting_ref = $5, waiting_since = $6, \
                     pieces = $7, failures = $8, next = $9, deadline = $10, ended_at = $11, ended_by = $12, \
                     result = $13, posted_at = $14 WHERE id = $1 AND state = $2 RETURNING id",
                    &[
                        &t.id,
                        &from.as_str(),
                        &t.state.as_str(),
                        &t.waiting_for,
                        &t.waiting_ref,
                        &o(t.waiting_since),
                        &(t.pieces as i32),
                        &(t.failures as i32),
                        &t.next,
                        &(t.deadline as i64),
                        &o(t.ended_at),
                        &t.ended_by,
                        &t.result,
                        &o(t.posted_at),
                    ],
                )
                .await?;
                if rows.is_empty() {
                    return Err(TaskError::State);
                }
                Ok(())
            }
        }
    }

    /// Tasks waiting for their next piece, oldest first.
    pub async fn due(&self) -> R<Vec<LongTask>> {
        self.select(|t| t.state == State::Due, "state = 'due'")
            .await
    }

    /// Every task in progress, oldest first.
    pub async fn live(&self) -> R<Vec<LongTask>> {
        self.select(|t| t.state.live(), &format!("state IN {LIVE}"))
            .await
    }

    /// Tasks whose result hasn't been posted yet, oldest first.
    pub async fn unposted(&self) -> R<Vec<LongTask>> {
        self.select(|t| t.result.is_some(), "result IS NOT NULL")
            .await
    }

    /// The tasks waiting on this approval request or site.
    pub async fn waiting_on(&self, reference: &str) -> R<Vec<LongTask>> {
        match self {
            Store::Memory { mem, broken } => Ok(Self::mem(mem, *broken)?
                .tasks
                .iter()
                .filter(|t| t.state == State::Waiting && t.waiting_ref == reference)
                .cloned()
                .collect()),
            Store::Postgres { db } => Ok(Self::query(
                db,
                &format!(
                    "SELECT {COLS} FROM long_tasks WHERE state = 'waiting' AND waiting_ref = $1"
                ),
                &[&reference],
            )
            .await?
            .iter()
            .map(row_task)
            .collect()),
        }
    }

    /// After a restart: a piece that was in progress is lost, and its
    /// task is due again. The piece counts. Returns how many.
    pub async fn interrupted(&self) -> R<usize> {
        match self {
            Store::Memory { mem, broken } => {
                let mut n = 0;
                for t in &mut Self::mem(mem, *broken)?.tasks {
                    if t.state == State::Running {
                        t.state = State::Due;
                        n += 1;
                    }
                }
                Ok(n)
            }
            Store::Postgres { db } => Ok(Self::query(
                db,
                "UPDATE long_tasks SET state = 'due' WHERE state = 'running' RETURNING id",
                &[],
            )
            .await?
            .len()),
        }
    }

    /// Records a step.
    pub async fn add_step(&self, s: &Step) -> R<()> {
        let s = check_step(s)?;
        match self {
            Store::Memory { mem, broken } => {
                let mut m = Self::mem(mem, *broken)?;
                let id = m.steps.last().map(|x| x.id).unwrap_or(0) + 1;
                m.steps.push(Step { id, ..s });
                Ok(())
            }
            Store::Postgres { db } => {
                Self::query(
                    db,
                    "INSERT INTO task_steps (long_task, run, piece, at, connector, method, effect, outcome, confirmed, digest, summary) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) RETURNING id",
                    &[
                        &s.long_task,
                        &s.run,
                        &(s.piece as i32),
                        &(s.at as i64),
                        &s.connector,
                        &s.method,
                        &s.effect,
                        &s.outcome,
                        &s.confirmed,
                        &s.digest,
                        &s.summary,
                    ],
                )
                .await?;
                Ok(())
            }
        }
    }

    /// A task's or a run's steps, in order.
    pub async fn steps(&self, of: Of<'_>) -> R<Vec<Step>> {
        match self {
            Store::Memory { mem, broken } => Ok(Self::mem(mem, *broken)?
                .steps
                .iter()
                .filter(|s| match of {
                    Of::Task(id) => s.long_task.as_deref() == Some(id),
                    Of::Run(id) => s.run.as_deref() == Some(id),
                })
                .cloned()
                .collect()),
            Store::Postgres { db } => {
                let (col, id) = match of {
                    Of::Task(id) => ("long_task", id),
                    Of::Run(id) => ("run", id),
                };
                Ok(Self::query(
                    db,
                    &format!("SELECT {STEP_COLS} FROM task_steps WHERE {col} = $1 ORDER BY id"),
                    &[&id],
                )
                .await?
                .iter()
                .map(row_step)
                .collect())
            }
        }
    }

    /// Deletes one of `owner`'s ended tasks, with its steps.
    pub async fn delete(&self, owner: &str, id: &str) -> R<()> {
        if self.get(owner, id).await?.state.live() {
            return Err(TaskError::State);
        }
        match self {
            Store::Memory { mem, broken } => {
                let mut m = Self::mem(mem, *broken)?;
                m.tasks.retain(|t| t.id != id);
                m.steps.retain(|s| s.long_task.as_deref() != Some(id));
                Ok(())
            }
            Store::Postgres { db } => {
                // The steps go with it (ON DELETE CASCADE).
                Self::query(
                    db,
                    &format!(
                        "DELETE FROM long_tasks WHERE id = $1 AND owner = $2 AND state NOT IN {LIVE} RETURNING id"
                    ),
                    &[&id, &owner],
                )
                .await?;
                Ok(())
            }
        }
    }

    /// Deletes tasks that ended before `before` and hold no unposted
    /// result, with their steps (research R11). Returns how many.
    pub async fn prune(&self, before: u64) -> R<usize> {
        match self {
            Store::Memory { mem, broken } => {
                let mut m = Self::mem(mem, *broken)?;
                let gone: Vec<String> = m
                    .tasks
                    .iter()
                    .filter(|t| {
                        !t.state.live()
                            && t.result.is_none()
                            && t.ended_at.is_some_and(|e| e < before)
                    })
                    .map(|t| t.id.clone())
                    .collect();
                m.tasks.retain(|t| !gone.contains(&t.id));
                m.steps
                    .retain(|s| !s.long_task.as_ref().is_some_and(|id| gone.contains(id)));
                Ok(gone.len())
            }
            Store::Postgres { db } => Ok(Self::query(
                db,
                &format!(
                    "DELETE FROM long_tasks WHERE state NOT IN {LIVE} AND result IS NULL AND ended_at < $1 RETURNING id"
                ),
                &[&(before as i64)],
            )
            .await?
            .len()),
        }
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
pub mod tests;
