//! The schedule store (specs/022 data-model.md): schedules, their tasks
//! and each person's main chat with an agent, in the gateway's database,
//! or in memory for tests.
//!
//! Everything a person, an agent or the operator asks for takes an owner,
//! and a wrong owner gets the same answer as a missing schedule
//! ([`StoreError::NotFound`]). The functions without an owner (`due`,
//! `ran`, the task functions) are the scheduler's own: it works across
//! owners, and nothing an agent or a page calls reaches them.

use super::Trigger;
use sesh_core::util::Locked;
use std::collections::HashMap;
use std::sync::Mutex;

/// data-model.md `schedules.name`.
pub const NAME_MAX: usize = 60;
/// data-model.md `schedules.request`.
pub const REQUEST_MAX: usize = 2000;
/// data-model.md `tasks.error`.
pub const ERROR_MAX: usize = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Active,
    Paused,
    Cancelled,
    Ended,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Active => "active",
            State::Paused => "paused",
            State::Cancelled => "cancelled",
            State::Ended => "ended",
        }
    }

    fn parse(s: &str) -> State {
        match s {
            "active" => State::Active,
            "paused" => State::Paused,
            "cancelled" => State::Cancelled,
            // An unreadable state never runs.
            _ => State::Ended,
        }
    }

    /// Still counted against the owner's cap, and listed.
    pub fn live(self) -> bool {
        matches!(self, State::Active | State::Paused)
    }
}

/// Why a schedule is paused (data-model.md `schedules.paused_why`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PausedWhy {
    Person,
    Operator,
    Failures,
    AgentGone,
    Unlinked,
}

impl PausedWhy {
    pub fn as_str(self) -> &'static str {
        match self {
            PausedWhy::Person => "person",
            PausedWhy::Operator => "operator",
            PausedWhy::Failures => "failures",
            PausedWhy::AgentGone => "agent_gone",
            PausedWhy::Unlinked => "unlinked",
        }
    }
}

/// Who ended a schedule (data-model.md `schedules.ended_by`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndedBy {
    Person,
    Agent,
    Operator,
    Date,
}

impl EndedBy {
    pub fn as_str(self) -> &'static str {
        match self {
            EndedBy::Person => "person",
            EndedBy::Agent => "agent",
            EndedBy::Operator => "operator",
            EndedBy::Date => "date",
        }
    }
}

/// One standing request (data-model.md `schedules`).
#[derive(Debug, Clone, PartialEq)]
pub struct Schedule {
    pub id: String,
    pub owner: String,
    pub agent: String,
    pub name: String,
    pub request: String,
    pub trigger: Trigger,
    pub ends_at: u64,
    pub period_secs: u64,
    pub state: State,
    pub paused_why: String,
    /// The chat it posts to; empty means the owner's main chat.
    pub chat_id: String,
    pub loud: bool,
    pub next_run_at: Option<u64>,
    pub failures: u32,
    pub page_digest: String,
    pub approved_request: String,
    pub created_at: u64,
    pub ended_by: String,
    /// The person has been offered an extension for the current end date.
    pub extend_offered: bool,
}

/// A change of state (data-model.md "States").
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Change {
    Pause(PausedWhy),
    /// Back to active, due next at the given time (never a missed one).
    Resume {
        next_run_at: u64,
    },
    Cancel(EndedBy),
    /// The end date passed.
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Run,
    Check,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Run => "run",
            Kind::Check => "check",
        }
    }
}

/// data-model.md `tasks.status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Waiting,
    Running,
    Done,
    Nothing,
    CutShort,
    Failed,
    Skipped,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Waiting => "waiting",
            Status::Running => "running",
            Status::Done => "done",
            Status::Nothing => "nothing",
            Status::CutShort => "cut_short",
            Status::Failed => "failed",
            Status::Skipped => "skipped",
        }
    }

    fn parse(s: &str) -> Status {
        match s {
            "waiting" => Status::Waiting,
            "running" => Status::Running,
            "done" => Status::Done,
            "nothing" => Status::Nothing,
            "cut_short" => Status::CutShort,
            "skipped" => Status::Skipped,
            _ => Status::Failed,
        }
    }

    /// The run is over.
    pub fn ended(self) -> bool {
        !matches!(self, Status::Waiting | Status::Running)
    }
}

/// One run or check of a schedule (data-model.md `tasks`).
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub id: String,
    pub schedule: String,
    pub due_at: u64,
    pub started_at: Option<u64>,
    pub ended_at: Option<u64>,
    pub kind: Kind,
    pub status: Status,
    /// The reply's text, only until it is posted.
    pub result: Option<String>,
    pub posted_at: Option<u64>,
    /// The approval requests the run asked.
    pub requests: Vec<String>,
    pub error: String,
}

impl Task {
    pub fn new(schedule: &str, kind: Kind, due_at: u64) -> Task {
        Task {
            id: crate::approvals::new_id(),
            schedule: schedule.into(),
            due_at,
            started_at: None,
            ended_at: None,
            kind,
            status: Status::Waiting,
            result: None,
            posted_at: None,
            requests: vec![],
            error: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StoreError {
    /// No such schedule for this owner: missing, or someone else's.
    NotFound,
    /// The owner already has this many active or paused schedules.
    Cap(u32),
    /// A field breaks its rule in data-model.md; the text names the field.
    Invalid(&'static str),
    /// The change isn't allowed from the schedule's state.
    State,
    /// This approval request already made a schedule.
    Duplicate,
    /// The store couldn't be read or written.
    Unavailable,
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::NotFound => write!(f, "no such schedule"),
            StoreError::Cap(n) => write!(f, "you already have {n} schedules, the most allowed"),
            StoreError::Invalid(what) => write!(f, "{what}"),
            StoreError::State => write!(f, "the schedule has ended"),
            StoreError::Duplicate => write!(f, "that request already made a schedule"),
            StoreError::Unavailable => write!(f, "schedules are unavailable"),
        }
    }
}

type R<T> = Result<T, StoreError>;

/// The rules a new schedule must meet (data-model.md `schedules.name`,
/// `schedules.request`, `schedules.ends_at`, `schedules.period_secs`).
fn check_new(s: &Schedule) -> R<()> {
    let n = s.name.chars().count();
    if n == 0 || n > NAME_MAX {
        return Err(StoreError::Invalid("name must be 1-60 characters"));
    }
    let n = s.request.chars().count();
    if n == 0 || n > REQUEST_MAX {
        return Err(StoreError::Invalid("request must be 1-2000 characters"));
    }
    if s.ends_at <= s.created_at || s.period_secs == 0 {
        return Err(StoreError::Invalid("a schedule must end after it starts"));
    }
    if s.state != State::Active || s.next_run_at.is_none() {
        return Err(StoreError::Invalid("a new schedule is active and due"));
    }
    if s.owner.is_empty() || s.agent.is_empty() || s.approved_request.is_empty() {
        return Err(StoreError::Invalid(
            "a schedule has an owner, an agent and an approval",
        ));
    }
    Ok(())
}

/// Applies `change` to `s`, or refuses it: nothing leaves `cancelled` or
/// `ended`, only an active schedule pauses, only a paused one resumes.
fn apply(s: &mut Schedule, change: Change) -> R<()> {
    match (s.state, change) {
        (State::Active, Change::Pause(why)) => {
            s.state = State::Paused;
            s.paused_why = why.as_str().into();
            s.next_run_at = None;
        }
        (State::Paused, Change::Resume { next_run_at }) => {
            s.state = State::Active;
            s.paused_why.clear();
            s.failures = 0;
            s.next_run_at = Some(next_run_at);
        }
        (State::Active | State::Paused, Change::Cancel(by)) => {
            s.state = State::Cancelled;
            s.paused_why.clear();
            s.ended_by = by.as_str().into();
            s.next_run_at = None;
        }
        (State::Active | State::Paused, Change::End) => {
            s.state = State::Ended;
            s.paused_why.clear();
            s.ended_by = EndedBy::Date.as_str().into();
            s.next_run_at = None;
        }
        _ => return Err(StoreError::State),
    }
    Ok(())
}

fn cut(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// A way in to one of a person's pages (data-model.md `page_grants`).
struct Grant {
    id: String,
    owner: String,
    secret_sha256: String,
    expires_at: u64,
    page: Page,
}

/// The page a grant opens, and no other (specs/024 data-model.md
/// `page_grants.page`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Schedules,
    Memories,
    /// The card of a person's stored logins (specs/033).
    Logins,
    /// The agenda card of a person's calendar (specs/035).
    Agenda,
}

impl Page {
    pub fn as_str(self) -> &'static str {
        match self {
            Page::Schedules => "schedules",
            Page::Memories => "memories",
            Page::Logins => "logins",
            Page::Agenda => "agenda",
        }
    }
}

/// How long a grant the operator hands over lasts (`sesh memory link`).
pub const LINK_SECS: u64 = 86_400;

/// A person's own notification settings (data-model.md
/// `notify_settings`). Quiet hours are local times ("22:00"), both empty
/// for off.
#[derive(Debug, Clone, PartialEq)]
pub struct NotifySettings {
    pub quiet_from: String,
    pub quiet_to: String,
    pub daily_max: u32,
    pub results_on: bool,
}

impl Default for NotifySettings {
    fn default() -> Self {
        NotifySettings {
            quiet_from: String::new(),
            quiet_to: String::new(),
            daily_max: 10,
            results_on: true,
        }
    }
}

/// "HH:MM" as (hour, minute).
pub fn clock(s: &str) -> Option<(i8, i8)> {
    let (h, m) = s
        .split_once(':')
        .filter(|(h, m)| h.len() == 2 && m.len() == 2)?;
    let (h, m) = (h.parse::<i8>().ok()?, m.parse::<i8>().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some((h, m))
}

impl NotifySettings {
    /// The rules of data-model.md `notify_settings`.
    pub fn check(&self) -> Result<(), StoreError> {
        let both_empty = self.quiet_from.is_empty() && self.quiet_to.is_empty();
        let both_times = clock(&self.quiet_from).is_some() && clock(&self.quiet_to).is_some();
        if !(both_empty || both_times) {
            return Err(StoreError::Invalid(
                "quiet hours are two times like 22:00 and 07:00, or both empty",
            ));
        }
        if self.daily_max > 1000 {
            return Err(StoreError::Invalid("the daily limit is at most 1000"));
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Mem {
    schedules: Vec<Schedule>,
    tasks: Vec<Task>,
    main: HashMap<(String, String), String>,
    grants: Vec<Grant>,
    settings: HashMap<String, NotifySettings>,
    /// Held notifications: (owner, kind).
    queue: Vec<(String, String)>,
    /// (owner, local day) → result notifications sent.
    counts: HashMap<(String, String), u32>,
}

/// How long a page grant lasts: 30 days from the post that carries it.
pub const GRANT_SECS: u64 = 30 * 86_400;

pub enum Store {
    Postgres { db: crate::db::Db },
    Memory { mem: Mutex<Mem>, broken: bool },
}

const SCHED_COLS: &str = "id, owner, agent, name, request, trigger::text, ends_at, period_secs, state, paused_why, chat_id, loud, next_run_at, failures, page_digest, approved_request, created_at, ended_by, extend_offered";
const TASK_COLS: &str = "id, schedule, due_at, started_at, ended_at, kind, status, result, posted_at, requests::text, error";

fn row_schedule(r: &tokio_postgres::Row) -> Schedule {
    let trigger = serde_json::from_str(&r.get::<_, String>(5))
        .ok()
        // A stored trigger was checked when it was approved; the minimum
        // may have been raised since, and must not break reading it.
        .and_then(|v| Trigger::parse(&v, 1).ok());
    let unreadable = trigger.is_none();
    Schedule {
        id: r.get(0),
        owner: r.get(1),
        agent: r.get(2),
        name: r.get(3),
        request: r.get(4),
        trigger: trigger.unwrap_or(Trigger::Every { minutes: 1440 }),
        ends_at: r.get::<_, i64>(6) as u64,
        period_secs: r.get::<_, i64>(7) as u64,
        // A schedule whose trigger can't be read never runs.
        state: if unreadable {
            State::Ended
        } else {
            State::parse(&r.get::<_, String>(8))
        },
        paused_why: r.get(9),
        chat_id: r.get(10),
        loud: r.get(11),
        next_run_at: r.get::<_, Option<i64>>(12).map(|v| v as u64),
        failures: r.get::<_, i32>(13) as u32,
        page_digest: r.get(14),
        approved_request: r.get(15),
        created_at: r.get::<_, i64>(16) as u64,
        ended_by: r.get(17),
        extend_offered: r.get(18),
    }
}

fn row_task(r: &tokio_postgres::Row) -> Task {
    let o = |i: usize| r.get::<_, Option<i64>>(i).map(|v| v as u64);
    Task {
        id: r.get(0),
        schedule: r.get(1),
        due_at: r.get::<_, i64>(2) as u64,
        started_at: o(3),
        ended_at: o(4),
        kind: if r.get::<_, String>(5) == "check" {
            Kind::Check
        } else {
            Kind::Run
        },
        status: Status::parse(&r.get::<_, String>(6)),
        result: r.get(7),
        posted_at: o(8),
        requests: serde_json::from_str(&r.get::<_, String>(9)).unwrap_or_default(),
        error: r.get(10),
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
        let mut g = db.lock().await.map_err(|_| StoreError::Unavailable)?;
        let res = {
            let c = g.as_ref().expect("connected");
            c.query(sql, params).await
        };
        crate::db::Db::done(&mut g, res).map_err(|e| {
            if e.code() == Some(&tokio_postgres::error::SqlState::UNIQUE_VIOLATION) {
                StoreError::Duplicate
            } else {
                StoreError::Unavailable
            }
        })
    }

    /// Saves a new schedule, unless the owner already has `cap` active or
    /// paused ones, or its approval request already made one.
    pub async fn insert(&self, s: &Schedule, cap: u32) -> R<()> {
        check_new(s)?;
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                let mut m = mem.locked();
                if m.schedules
                    .iter()
                    .any(|x| x.id == s.id || x.approved_request == s.approved_request)
                {
                    return Err(StoreError::Duplicate);
                }
                let live = m
                    .schedules
                    .iter()
                    .filter(|x| x.owner == s.owner && x.state.live())
                    .count();
                if live >= cap as usize {
                    return Err(StoreError::Cap(cap));
                }
                m.schedules.push(s.clone());
                Ok(())
            }
            Store::Postgres { db } => {
                let trigger = s.trigger.to_json().to_string();
                let rows = Self::query(
                    db,
                    "INSERT INTO schedules (id, owner, agent, name, request, trigger, ends_at, period_secs, state, chat_id, loud, next_run_at, approved_request, created_at) \
                     SELECT $1, $2, $3, $4, $5, CAST($6::text AS jsonb), $7, $8, 'active', $9, $10, $11, $12, $13 \
                     WHERE (SELECT count(*) FROM schedules WHERE owner = $2 AND state IN ('active', 'paused')) < $14 \
                     RETURNING id",
                    &[
                        &s.id,
                        &s.owner,
                        &s.agent,
                        &s.name,
                        &s.request,
                        &trigger,
                        &(s.ends_at as i64),
                        &(s.period_secs as i64),
                        &s.chat_id,
                        &s.loud,
                        &s.next_run_at.map(|v| v as i64),
                        &s.approved_request,
                        &(s.created_at as i64),
                        &(cap as i64),
                    ],
                )
                .await?;
                if rows.is_empty() {
                    return Err(StoreError::Cap(cap));
                }
                Ok(())
            }
        }
    }

    /// One of `owner`'s schedules, in any state.
    pub async fn get(&self, owner: &str, id: &str) -> R<Schedule> {
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                mem.locked()
                    .schedules
                    .iter()
                    .find(|s| s.id == id && s.owner == owner)
                    .cloned()
                    .ok_or(StoreError::NotFound)
            }
            Store::Postgres { db } => Self::query(
                db,
                &format!("SELECT {SCHED_COLS} FROM schedules WHERE id = $1 AND owner = $2"),
                &[&id, &owner],
            )
            .await?
            .first()
            .map(row_schedule)
            .ok_or(StoreError::NotFound),
        }
    }

    /// `owner`'s schedules, newest first: the active and paused ones, or
    /// with `all` the cancelled and ended ones too.
    pub async fn list(&self, owner: &str, all: bool) -> R<Vec<Schedule>> {
        let mut out = match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                mem.locked()
                    .schedules
                    .iter()
                    .filter(|s| s.owner == owner)
                    .cloned()
                    .collect::<Vec<_>>()
            }
            Store::Postgres { db } => Self::query(
                db,
                &format!("SELECT {SCHED_COLS} FROM schedules WHERE owner = $1"),
                &[&owner],
            )
            .await?
            .iter()
            .map(row_schedule)
            .collect(),
        };
        out.retain(|s| all || s.state.live());
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(a.id.cmp(&b.id)));
        Ok(out)
    }

    /// Changes one of `owner`'s schedules' state, and returns it as it is
    /// now.
    pub async fn change(&self, owner: &str, id: &str, change: Change) -> R<Schedule> {
        let mut s = self.get(owner, id).await?;
        let was = s.state;
        apply(&mut s, change)?;
        match self {
            Store::Memory { mem, .. } => {
                let mut m = mem.locked();
                let slot = m
                    .schedules
                    .iter_mut()
                    .find(|x| x.id == id && x.owner == owner && x.state == was)
                    .ok_or(StoreError::State)?;
                *slot = s.clone();
            }
            Store::Postgres { db } => {
                // Only from the state it was read in, so two changes at
                // once can't both win.
                let rows = Self::query(
                    db,
                    "UPDATE schedules SET state = $3, paused_why = $4, ended_by = $5, next_run_at = $6, failures = $7 \
                     WHERE id = $1 AND owner = $2 AND state = $8 RETURNING id",
                    &[
                        &id,
                        &owner,
                        &s.state.as_str(),
                        &s.paused_why,
                        &s.ended_by,
                        &s.next_run_at.map(|v| v as i64),
                        &(s.failures as i32),
                        &was.as_str(),
                    ],
                )
                .await?;
                if rows.is_empty() {
                    return Err(StoreError::State);
                }
            }
        }
        Ok(s)
    }

    /// Moves one of `owner`'s live schedules' end on by its own period,
    /// never past `latest` (data-model.md `schedules.ends_at`).
    pub async fn extend(&self, owner: &str, id: &str, latest: u64) -> R<Schedule> {
        let mut s = self.get(owner, id).await?;
        if !s.state.live() {
            return Err(StoreError::State);
        }
        s.ends_at = (s.ends_at + s.period_secs).min(latest).max(s.ends_at);
        self.set(owner, id, "ends_at", Field::Num(s.ends_at))
            .await?;
        // A new end date can be offered an extension of its own.
        s.extend_offered = false;
        self.set(owner, id, "extend_offered", Field::Bool(false))
            .await?;
        Ok(s)
    }

    /// Where one of `owner`'s schedules posts: a chat, or empty for the
    /// main chat.
    pub async fn set_chat(&self, owner: &str, id: &str, chat: &str) -> R<()> {
        self.set(owner, id, "chat_id", Field::Text(chat.into()))
            .await
    }

    /// Records that `owner` was offered an extension of this schedule.
    pub async fn offered_extension(&self, owner: &str, id: &str) -> R<()> {
        self.set(owner, id, "extend_offered", Field::Bool(true))
            .await
    }

    /// A new way in to `owner`'s schedules page, lasting [`GRANT_SECS`]:
    /// its id and its secret. Only the secret's hash is kept.
    pub async fn grant(&self, owner: &str, now: u64) -> R<(String, String)> {
        self.grant_for(owner, Page::Schedules, GRANT_SECS, now)
            .await
    }

    /// A new way in to one of `owner`'s pages, lasting `ttl` seconds: its
    /// id and its secret. It opens `page` only (specs/024 R6).
    pub async fn grant_for(
        &self,
        owner: &str,
        page: Page,
        ttl: u64,
        now: u64,
    ) -> R<(String, String)> {
        let (id, secret) = (crate::approvals::new_id(), crate::approvals::new_secret());
        let sha = crate::approvals::sha256_hex(&secret);
        let expires = now + ttl;
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                let mut m = mem.locked();
                m.grants.retain(|g| g.expires_at > now);
                m.grants.push(Grant {
                    id: id.clone(),
                    owner: owner.into(),
                    secret_sha256: sha,
                    expires_at: expires,
                    page,
                });
            }
            Store::Postgres { db } => {
                Self::query(
                    db,
                    "WITH gone AS (DELETE FROM page_grants WHERE expires_at <= $5) \
                     INSERT INTO page_grants (id, owner, secret_sha256, expires_at, page) VALUES ($1, $2, $3, $4, $6) RETURNING id",
                    &[&id, &owner, &sha, &(expires as i64), &(now as i64), &page.as_str()],
                )
                .await?;
            }
        }
        Ok((id, secret))
    }

    /// Whose schedules page grant `id` opens, if `secret` is its secret
    /// and it hasn't expired. A wrong secret, an unknown id and an expired
    /// grant all get the same answer.
    pub async fn grant_owner(&self, id: &str, secret: &str, now: u64) -> R<Option<String>> {
        self.grant_owner_for(id, secret, Page::Schedules, now).await
    }

    /// Whose `page` grant `id` opens. A grant for another page gets the
    /// answer a wrong secret gets.
    pub async fn grant_owner_for(
        &self,
        id: &str,
        secret: &str,
        page: Page,
        now: u64,
    ) -> R<Option<String>> {
        let found: Option<(String, String, u64)> = match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                mem.locked()
                    .grants
                    .iter()
                    .find(|g| g.id == id && g.page == page)
                    .map(|g| (g.owner.clone(), g.secret_sha256.clone(), g.expires_at))
            }
            Store::Postgres { db } => Self::query(
                db,
                "SELECT owner, secret_sha256, expires_at FROM page_grants WHERE id = $1 AND page = $2",
                &[&id, &page.as_str()],
            )
            .await?
            .first()
            .map(|r| (r.get(0), r.get(1), r.get::<_, i64>(2) as u64)),
        };
        Ok(found.and_then(|(owner, sha, expires)| {
            let ok = crate::approvals::ct_eq(&crate::approvals::sha256_hex(secret), &sha);
            (ok && expires > now).then_some(owner)
        }))
    }

    /// `owner`'s notification settings, or the defaults.
    pub async fn notify_settings(&self, owner: &str) -> R<NotifySettings> {
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                Ok(mem.locked().settings.get(owner).cloned().unwrap_or_default())
            }
            Store::Postgres { db } => Ok(Self::query(
                db,
                "SELECT quiet_from, quiet_to, daily_max, results_on FROM notify_settings WHERE owner = $1",
                &[&owner],
            )
            .await?
            .first()
            .map(|r| NotifySettings {
                quiet_from: r.get(0),
                quiet_to: r.get(1),
                daily_max: r.get::<_, i32>(2) as u32,
                results_on: r.get(3),
            })
            .unwrap_or_default()),
        }
    }

    /// Saves `owner`'s notification settings.
    pub async fn set_notify_settings(&self, owner: &str, set: &NotifySettings) -> R<()> {
        set.check()?;
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                mem.locked().settings.insert(owner.to_string(), set.clone());
                Ok(())
            }
            Store::Postgres { db } => {
                Self::query(
                    db,
                    "INSERT INTO notify_settings (owner, quiet_from, quiet_to, daily_max, results_on) VALUES ($1, $2, $3, $4, $5) \
                     ON CONFLICT (owner) DO UPDATE SET quiet_from = $2, quiet_to = $3, daily_max = $4, results_on = $5 RETURNING owner",
                    &[&owner, &set.quiet_from, &set.quiet_to, &(set.daily_max as i32), &set.results_on],
                )
                .await?;
                Ok(())
            }
        }
    }

    /// Holds a notification of `kind` for `owner` until their quiet hours
    /// end. Only that something waits is kept, never what.
    pub async fn hold(&self, owner: &str, kind: &str, now: u64) -> R<()> {
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                mem.locked()
                    .queue
                    .push((owner.to_string(), kind.to_string()));
                Ok(())
            }
            Store::Postgres { db } => {
                Self::query(
                    db,
                    "INSERT INTO notify_queue (owner, kind, subject, queued_at) VALUES ($1, $2, '', $3) RETURNING id",
                    &[&owner, &kind, &(now as i64)],
                )
                .await?;
                Ok(())
            }
        }
    }

    /// Everyone with held notifications: each owner and the kinds held.
    pub async fn held(&self) -> R<Vec<(String, Vec<String>)>> {
        let rows: Vec<(String, String)> = match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                mem.locked().queue.clone()
            }
            Store::Postgres { db } => {
                Self::query(db, "SELECT owner, kind FROM notify_queue ORDER BY id", &[])
                    .await?
                    .iter()
                    .map(|r| (r.get(0), r.get(1)))
                    .collect()
            }
        };
        let mut out: Vec<(String, Vec<String>)> = vec![];
        for (owner, kind) in rows {
            match out.iter_mut().find(|(o, _)| *o == owner) {
                Some((_, kinds)) => kinds.push(kind),
                None => out.push((owner, vec![kind])),
            }
        }
        Ok(out)
    }

    /// Forgets what was held for `owner`, once they have been told.
    pub async fn release(&self, owner: &str) -> R<()> {
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                mem.locked().queue.retain(|(o, _)| o != owner);
                Ok(())
            }
            Store::Postgres { db } => {
                Self::query(
                    db,
                    "DELETE FROM notify_queue WHERE owner = $1 RETURNING id",
                    &[&owner],
                )
                .await?;
                Ok(())
            }
        }
    }

    /// Counts one more result notification for `owner` on local day
    /// `day`, unless `max` have been sent already; whether it may be sent.
    pub async fn count_result(&self, owner: &str, day: &str, max: u32) -> R<bool> {
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                let mut m = mem.locked();
                let n = m
                    .counts
                    .entry((owner.to_string(), day.to_string()))
                    .or_insert(0);
                if *n >= max {
                    return Ok(false);
                }
                *n += 1;
                Ok(true)
            }
            Store::Postgres { db } => {
                if max == 0 {
                    return Ok(false);
                }
                Ok(!Self::query(
                    db,
                    "INSERT INTO notify_counts (owner, local_day, sent) VALUES ($1, $2, 1) \
                     ON CONFLICT (owner, local_day) DO UPDATE SET sent = notify_counts.sent + 1 \
                     WHERE notify_counts.sent < $3 RETURNING sent",
                    &[&owner, &day, &(max as i32)],
                )
                .await?
                .is_empty())
            }
        }
    }

    /// Whether one of `owner`'s schedules may notify during quiet hours.
    pub async fn set_loud(&self, owner: &str, id: &str, loud: bool) -> R<()> {
        self.set(owner, id, "loud", Field::Bool(loud)).await
    }

    async fn set(&self, owner: &str, id: &str, col: &'static str, v: Field) -> R<()> {
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                let mut m = mem.locked();
                let s = m
                    .schedules
                    .iter_mut()
                    .find(|s| s.id == id && s.owner == owner)
                    .ok_or(StoreError::NotFound)?;
                match (col, v) {
                    ("ends_at", Field::Num(n)) => s.ends_at = n,
                    ("chat_id", Field::Text(t)) => s.chat_id = t,
                    ("loud", Field::Bool(b)) => s.loud = b,
                    ("extend_offered", Field::Bool(b)) => s.extend_offered = b,
                    _ => return Err(StoreError::Invalid("unknown field")),
                }
                Ok(())
            }
            Store::Postgres { db } => {
                // `col` is one of this file's own names, never input.
                let sql = format!(
                    "UPDATE schedules SET {col} = $3 WHERE id = $1 AND owner = $2 RETURNING id"
                );
                let rows = match v {
                    Field::Num(n) => Self::query(db, &sql, &[&id, &owner, &(n as i64)]).await?,
                    Field::Text(t) => Self::query(db, &sql, &[&id, &owner, &t]).await?,
                    Field::Bool(b) => Self::query(db, &sql, &[&id, &owner, &b]).await?,
                };
                if rows.is_empty() {
                    return Err(StoreError::NotFound);
                }
                Ok(())
            }
        }
    }

    // The scheduler's own: across owners.

    /// A schedule by its id alone: for a task the scheduler already holds.
    pub async fn by_id(&self, id: &str) -> R<Schedule> {
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                mem.locked()
                    .schedules
                    .iter()
                    .find(|s| s.id == id)
                    .cloned()
                    .ok_or(StoreError::NotFound)
            }
            Store::Postgres { db } => Self::query(
                db,
                &format!("SELECT {SCHED_COLS} FROM schedules WHERE id = $1"),
                &[&id],
            )
            .await?
            .first()
            .map(row_schedule)
            .ok_or(StoreError::NotFound),
        }
    }

    /// Active schedules due at or before `now`, the longest overdue first.
    pub async fn due(&self, now: u64) -> R<Vec<Schedule>> {
        let mut out = match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                mem.locked()
                    .schedules
                    .iter()
                    .filter(|s| s.state == State::Active && s.next_run_at.is_some_and(|t| t <= now))
                    .cloned()
                    .collect::<Vec<_>>()
            }
            Store::Postgres { db } => Self::query(
                db,
                &format!(
                    "SELECT {SCHED_COLS} FROM schedules WHERE state = 'active' AND next_run_at <= $1"
                ),
                &[&(now as i64)],
            )
            .await?
            .iter()
            .map(row_schedule)
            .filter(|s| s.state == State::Active)
            .collect(),
        };
        out.sort_by_key(|s| s.next_run_at);
        Ok(out)
    }

    /// Every live schedule, for the scheduler's checks of agents and
    /// owners.
    pub async fn live(&self) -> R<Vec<Schedule>> {
        Ok(match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                mem.locked()
                    .schedules
                    .iter()
                    .filter(|s| s.state.live())
                    .cloned()
                    .collect()
            }
            Store::Postgres { db } => Self::query(
                db,
                &format!("SELECT {SCHED_COLS} FROM schedules WHERE state IN ('active', 'paused')"),
                &[],
            )
            .await?
            .iter()
            .map(row_schedule)
            .filter(|s| s.state.live())
            .collect(),
        })
    }

    /// After a run or check of an active schedule: when it is next due,
    /// its failures in a row, and, for a page watch, the page's digest.
    pub async fn ran(
        &self,
        id: &str,
        next_run_at: u64,
        failures: u32,
        page_digest: Option<&str>,
    ) -> R<()> {
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                let mut m = mem.locked();
                let s = m
                    .schedules
                    .iter_mut()
                    .find(|s| s.id == id && s.state == State::Active)
                    .ok_or(StoreError::NotFound)?;
                s.next_run_at = Some(next_run_at);
                s.failures = failures;
                if let Some(d) = page_digest {
                    s.page_digest = d.into();
                }
                Ok(())
            }
            Store::Postgres { db } => {
                let rows = Self::query(
                    db,
                    "UPDATE schedules SET next_run_at = $2, failures = $3, page_digest = coalesce($4, page_digest) \
                     WHERE id = $1 AND state = 'active' RETURNING id",
                    &[
                        &id,
                        &(next_run_at as i64),
                        &(failures as i32),
                        &page_digest,
                    ],
                )
                .await?;
                if rows.is_empty() {
                    return Err(StoreError::NotFound);
                }
                Ok(())
            }
        }
    }

    /// Saves a task as it is: a new one, or one that moved on. A posted
    /// task keeps no result (data-model.md `tasks.result`), and its error
    /// is cut to `tasks.error`'s length.
    pub async fn save_task(&self, t: &Task) -> R<()> {
        let mut t = t.clone();
        t.error = cut(&t.error, ERROR_MAX);
        if t.posted_at.is_some() {
            t.result = None;
        }
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                let mut m = mem.locked();
                match m.tasks.iter_mut().find(|x| x.id == t.id) {
                    Some(slot) => *slot = t,
                    None => m.tasks.push(t),
                }
                Ok(())
            }
            Store::Postgres { db } => {
                let requests = serde_json::to_string(&t.requests).unwrap_or_else(|_| "[]".into());
                let o = |v: Option<u64>| v.map(|v| v as i64);
                Self::query(
                    db,
                    "INSERT INTO tasks (id, schedule, due_at, started_at, ended_at, kind, status, result, posted_at, requests, error) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, CAST($10::text AS jsonb), $11) \
                     ON CONFLICT (id) DO UPDATE SET started_at = $4, ended_at = $5, status = $7, result = $8, posted_at = $9, requests = CAST($10::text AS jsonb), error = $11 \
                     RETURNING id",
                    &[
                        &t.id,
                        &t.schedule,
                        &(t.due_at as i64),
                        &o(t.started_at),
                        &o(t.ended_at),
                        &t.kind.as_str(),
                        &t.status.as_str(),
                        &t.result,
                        &o(t.posted_at),
                        &requests,
                        &t.error,
                    ],
                )
                .await?;
                Ok(())
            }
        }
    }

    /// A schedule's tasks, newest first, at most `limit`.
    pub async fn tasks(&self, schedule: &str, limit: usize) -> R<Vec<Task>> {
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                let m = mem.locked();
                let mut out: Vec<Task> = m
                    .tasks
                    .iter()
                    .filter(|t| t.schedule == schedule)
                    .cloned()
                    .collect();
                out.reverse();
                out.sort_by_key(|t| std::cmp::Reverse(t.due_at));
                out.truncate(limit);
                Ok(out)
            }
            Store::Postgres { db } => Ok(Self::query(
                db,
                &format!(
                    "SELECT {TASK_COLS} FROM tasks WHERE schedule = $1 ORDER BY due_at DESC LIMIT $2"
                ),
                &[&schedule, &(limit as i64)],
            )
            .await?
            .iter()
            .map(row_task)
            .collect()),
        }
    }

    /// Tasks whose result still waits to be posted, the oldest first, so
    /// results reach a chat in order.
    pub async fn unposted(&self) -> R<Vec<Task>> {
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                let mut out: Vec<Task> = mem
                    .locked()
                    .tasks
                    .iter()
                    .filter(|t| t.result.is_some() && t.posted_at.is_none())
                    .cloned()
                    .collect();
                out.sort_by_key(|t| t.due_at);
                Ok(out)
            }
            Store::Postgres { db } => Ok(Self::query(
                db,
                &format!(
                    "SELECT {TASK_COLS} FROM tasks WHERE result IS NOT NULL AND posted_at IS NULL ORDER BY due_at"
                ),
                &[],
            )
            .await?
            .iter()
            .map(row_task)
            .collect()),
        }
    }

    /// Ended tasks that asked approval requests whose outcome hasn't
    /// been reported to the chat yet.
    pub async fn with_requests(&self) -> R<Vec<Task>> {
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                Ok(mem
                    .locked()
                    .tasks
                    .iter()
                    .filter(|t| !t.requests.is_empty() && t.status.ended())
                    .cloned()
                    .collect())
            }
            Store::Postgres { db } => Ok(Self::query(
                db,
                &format!(
                    "SELECT {TASK_COLS} FROM tasks WHERE requests <> '[]'::jsonb AND status NOT IN ('waiting', 'running')"
                ),
                &[],
            )
            .await?
            .iter()
            .map(row_task)
            .collect()),
        }
    }

    /// Deletes tasks that ended before `before`, except one whose result
    /// still waits to be posted. The history is kept as long as the audit
    /// log (data-model.md `tasks`). Returns how many went.
    pub async fn prune_tasks(&self, before: u64) -> R<usize> {
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                let mut m = mem.locked();
                let had = m.tasks.len();
                m.tasks.retain(|t| {
                    !(t.status.ended() && t.ended_at.is_some_and(|e| e < before) && t.result.is_none())
                });
                Ok(had - m.tasks.len())
            }
            Store::Postgres { db } => Ok(Self::query(
                db,
                "DELETE FROM tasks WHERE ended_at < $1 AND result IS NULL AND status NOT IN ('waiting', 'running') RETURNING id",
                &[&(before as i64)],
            )
            .await?
            .len()),
        }
    }

    /// Runs a restart left `running`: they become `failed`. Returns how
    /// many.
    pub async fn interrupted(&self, now: u64) -> R<usize> {
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                let mut n = 0;
                for t in mem.locked().tasks.iter_mut() {
                    if matches!(t.status, Status::Running | Status::Waiting) {
                        t.status = Status::Failed;
                        t.ended_at = Some(now);
                        t.error = "interrupted".into();
                        n += 1;
                    }
                }
                Ok(n)
            }
            Store::Postgres { db } => Ok(Self::query(
                db,
                "UPDATE tasks SET status = 'failed', ended_at = $1, error = 'interrupted' WHERE status IN ('running', 'waiting') RETURNING id",
                &[&(now as i64)],
            )
            .await?
            .len()),
        }
    }

    /// The main chat the gateway made for `owner` and `agent`, if any.
    pub async fn main_chat(&self, owner: &str, agent: &str) -> R<Option<String>> {
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                Ok(mem
                    .locked()
                    .main
                    .get(&(owner.to_string(), agent.to_string()))
                    .cloned())
            }
            Store::Postgres { db } => Ok(Self::query(
                db,
                "SELECT chat_id FROM main_chats WHERE owner = $1 AND agent = $2",
                &[&owner, &agent],
            )
            .await?
            .first()
            .map(|r| r.get(0))),
        }
    }

    /// Records, or replaces, the main chat for `owner` and `agent`.
    pub async fn set_main_chat(&self, owner: &str, agent: &str, chat: &str) -> R<()> {
        match self {
            Store::Memory { mem, broken } => {
                if *broken {
                    return Err(StoreError::Unavailable);
                }
                mem.locked()
                    .main
                    .insert((owner.to_string(), agent.to_string()), chat.to_string());
                Ok(())
            }
            Store::Postgres { db } => {
                Self::query(
                    db,
                    "INSERT INTO main_chats (owner, agent, chat_id) VALUES ($1, $2, $3) \
                     ON CONFLICT (owner, agent) DO UPDATE SET chat_id = $3 RETURNING owner",
                    &[&owner, &agent, &chat],
                )
                .await?;
                Ok(())
            }
        }
    }
}

enum Field {
    Num(u64),
    Text(String),
    Bool(bool),
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use serde_json::json;

    /// A new schedule for `owner`, made at 1000, due at 2000, ending after
    /// 30 days.
    pub fn sample(owner: &str, id: &str) -> Schedule {
        Schedule {
            id: id.into(),
            owner: owner.into(),
            agent: format!("{owner}bot"),
            name: "Ferry sailings".into(),
            request: "Tell me today's first three sailings.".into(),
            trigger: Trigger::parse(&json!({"every_minutes": 240}), 30).unwrap(),
            ends_at: 1000 + 30 * 86_400,
            period_secs: 30 * 86_400,
            state: State::Active,
            paused_why: String::new(),
            chat_id: String::new(),
            loud: false,
            next_run_at: Some(2000),
            failures: 0,
            page_digest: String::new(),
            approved_request: format!("req-{id}"),
            created_at: 1000,
            ended_by: String::new(),
            extend_offered: false,
        }
    }

    #[tokio::test]
    async fn a_schedule_is_saved_once_and_read_only_by_its_owner() {
        let st = Store::memory();
        st.insert(&sample("ana", "s1"), 20).await.unwrap();
        assert_eq!(st.get("ana", "s1").await.unwrap(), sample("ana", "s1"));
        // Another owner gets the same answer as for a missing one.
        assert_eq!(st.get("ben", "s1").await, Err(StoreError::NotFound));
        assert_eq!(st.get("ana", "nope").await, Err(StoreError::NotFound));
        assert_eq!(st.list("ben", true).await.unwrap(), vec![]);
        assert_eq!(st.list("ana", false).await.unwrap().len(), 1);
        // The same approval never makes a second schedule.
        let again = Schedule {
            id: "s2".into(),
            ..sample("ana", "s1")
        };
        assert_eq!(st.insert(&again, 20).await, Err(StoreError::Duplicate));
        assert_eq!(
            st.insert(&sample("ana", "s1"), 20).await,
            Err(StoreError::Duplicate)
        );
    }

    #[tokio::test]
    async fn the_fields_keep_their_rules() {
        let st = Store::memory();
        let bad = |f: fn(&mut Schedule)| {
            let mut s = sample("ana", "s1");
            f(&mut s);
            s
        };
        for (s, what) in [
            (bad(|s| s.name.clear()), "name"),
            (bad(|s| s.name = "x".repeat(61)), "name"),
            (bad(|s| s.request.clear()), "request"),
            (bad(|s| s.request = "x".repeat(2001)), "request"),
            (bad(|s| s.ends_at = s.created_at), "end"),
            (bad(|s| s.period_secs = 0), "end"),
            (bad(|s| s.state = State::Paused), "active"),
            (bad(|s| s.next_run_at = None), "active"),
            (bad(|s| s.owner.clear()), "owner"),
            (bad(|s| s.approved_request.clear()), "owner"),
        ] {
            match st.insert(&s, 20).await {
                Err(StoreError::Invalid(why)) => assert!(why.contains(what), "{why}"),
                other => panic!("{what}: {other:?}"),
            }
        }
        // The limits themselves are allowed, counted in characters.
        let mut s = sample("ana", "s1");
        s.name = "é".repeat(60);
        s.request = "é".repeat(2000);
        st.insert(&s, 20).await.unwrap();
    }

    #[tokio::test]
    async fn the_cap_counts_an_owners_active_and_paused_schedules() {
        let st = Store::memory();
        st.insert(&sample("ana", "a1"), 2).await.unwrap();
        st.insert(&sample("ana", "a2"), 2).await.unwrap();
        assert_eq!(
            st.insert(&sample("ana", "a3"), 2).await,
            Err(StoreError::Cap(2))
        );
        // Another owner's count is their own.
        st.insert(&sample("ben", "b1"), 2).await.unwrap();
        // A paused one still counts; a cancelled one doesn't.
        st.change("ana", "a1", Change::Pause(PausedWhy::Person))
            .await
            .unwrap();
        assert_eq!(
            st.insert(&sample("ana", "a3"), 2).await,
            Err(StoreError::Cap(2))
        );
        st.change("ana", "a1", Change::Cancel(EndedBy::Person))
            .await
            .unwrap();
        st.insert(&sample("ana", "a3"), 2).await.unwrap();
    }

    #[tokio::test]
    async fn states_move_only_the_ways_the_model_allows() {
        let st = Store::memory();
        st.insert(&sample("ana", "s1"), 20).await.unwrap();
        // Only a paused schedule resumes.
        assert_eq!(
            st.change("ana", "s1", Change::Resume { next_run_at: 9 })
                .await,
            Err(StoreError::State)
        );
        let s = st
            .change("ana", "s1", Change::Pause(PausedWhy::Failures))
            .await
            .unwrap();
        assert_eq!(
            (s.state, s.paused_why.as_str(), s.next_run_at),
            (State::Paused, "failures", None)
        );
        assert_eq!(
            st.change("ana", "s1", Change::Pause(PausedWhy::Person))
                .await,
            Err(StoreError::State),
            "already paused"
        );
        // Resuming takes the time it is given, and clears the failures.
        let s = st
            .change("ana", "s1", Change::Resume { next_run_at: 5000 })
            .await
            .unwrap();
        assert_eq!(
            (s.state, s.paused_why.as_str(), s.next_run_at),
            (State::Active, "", Some(5000))
        );
        assert_eq!(s.failures, 0);
        // Nobody else's.
        assert_eq!(
            st.change("ben", "s1", Change::Cancel(EndedBy::Agent)).await,
            Err(StoreError::NotFound)
        );
        let s = st
            .change("ana", "s1", Change::Cancel(EndedBy::Agent))
            .await
            .unwrap();
        assert_eq!(
            (s.state, s.ended_by.as_str(), s.next_run_at),
            (State::Cancelled, "agent", None)
        );
        // Nothing leaves cancelled, or ended.
        for c in [
            Change::Resume { next_run_at: 1 },
            Change::Pause(PausedWhy::Person),
            Change::Cancel(EndedBy::Person),
            Change::End,
        ] {
            assert_eq!(
                st.change("ana", "s1", c).await,
                Err(StoreError::State),
                "{c:?}"
            );
        }
        st.insert(&sample("ana", "s2"), 20).await.unwrap();
        st.change("ana", "s2", Change::Pause(PausedWhy::Person))
            .await
            .unwrap();
        let s = st.change("ana", "s2", Change::End).await.unwrap();
        assert_eq!((s.state, s.ended_by.as_str()), (State::Ended, "date"));
        assert_eq!(
            st.change("ana", "s2", Change::Resume { next_run_at: 1 })
                .await,
            Err(StoreError::State)
        );
        // Ended and cancelled ones stay in the history, not the list.
        assert_eq!(st.list("ana", false).await.unwrap(), vec![]);
        assert_eq!(st.list("ana", true).await.unwrap().len(), 2);
        assert_eq!(
            st.extend("ana", "s2", u64::MAX).await,
            Err(StoreError::State)
        );
    }

    #[tokio::test]
    async fn an_extension_adds_the_same_period_up_to_the_limit() {
        let st = Store::memory();
        st.insert(&sample("ana", "s1"), 20).await.unwrap();
        let end = sample("ana", "s1").ends_at;
        let period = 30 * 86_400;
        let s = st.extend("ana", "s1", u64::MAX).await.unwrap();
        assert_eq!(s.ends_at, end + period);
        // Never past the latest end the operator allows, and never earlier.
        let s = st.extend("ana", "s1", end + period + 10).await.unwrap();
        assert_eq!(s.ends_at, end + period + 10);
        let s = st.extend("ana", "s1", 5).await.unwrap();
        assert_eq!(s.ends_at, end + period + 10);
        assert_eq!(
            st.extend("ben", "s1", u64::MAX).await,
            Err(StoreError::NotFound)
        );
        assert_eq!(
            st.get("ana", "s1").await.unwrap().ends_at,
            end + period + 10
        );
    }

    #[tokio::test]
    async fn the_chat_and_quiet_hours_flag_are_the_owners_to_set() {
        let st = Store::memory();
        st.insert(&sample("ana", "s1"), 20).await.unwrap();
        st.set_chat("ana", "s1", "chat-9").await.unwrap();
        st.set_loud("ana", "s1", true).await.unwrap();
        let s = st.get("ana", "s1").await.unwrap();
        assert_eq!((s.chat_id.as_str(), s.loud), ("chat-9", true));
        assert_eq!(
            st.set_chat("ben", "s1", "x").await,
            Err(StoreError::NotFound)
        );
        assert_eq!(
            st.set_loud("ben", "s1", false).await,
            Err(StoreError::NotFound)
        );
        assert_eq!(st.get("ana", "s1").await.unwrap().chat_id, "chat-9");
        // The request, trigger and agent have no setter at all.
    }

    #[tokio::test]
    async fn due_is_the_active_ones_whose_time_has_come_oldest_first() {
        let st = Store::memory();
        let at = |id: &str, owner: &str, t: u64| Schedule {
            next_run_at: Some(t),
            ..sample(owner, id)
        };
        st.insert(&at("late", "ana", 100), 20).await.unwrap();
        st.insert(&at("later", "ben", 200), 20).await.unwrap();
        st.insert(&at("future", "ana", 900), 20).await.unwrap();
        st.insert(&at("paused", "ana", 50), 20).await.unwrap();
        st.change("ana", "paused", Change::Pause(PausedWhy::Person))
            .await
            .unwrap();
        let ids = |v: Vec<Schedule>| v.into_iter().map(|s| s.id).collect::<Vec<_>>();
        assert_eq!(ids(st.due(500).await.unwrap()), vec!["late", "later"]);
        assert_eq!(ids(st.due(99).await.unwrap()), Vec::<String>::new());
        assert_eq!(st.live().await.unwrap().len(), 4);
        // After a run: the next time, the failures, and a page's digest.
        st.ran("late", 700, 2, Some("abc")).await.unwrap();
        let s = st.get("ana", "late").await.unwrap();
        assert_eq!(
            (s.next_run_at, s.failures, s.page_digest.as_str()),
            (Some(700), 2, "abc")
        );
        st.ran("late", 800, 0, None).await.unwrap();
        assert_eq!(
            st.get("ana", "late").await.unwrap().page_digest,
            "abc",
            "kept"
        );
        // A paused schedule isn't given a next time behind its back.
        assert_eq!(
            st.ran("paused", 1, 0, None).await,
            Err(StoreError::NotFound)
        );
    }

    #[tokio::test]
    async fn a_task_keeps_its_result_only_until_it_is_posted() {
        let st = Store::memory();
        let mut t = Task::new("s1", Kind::Run, 2000);
        assert_eq!(t.status, Status::Waiting);
        st.save_task(&t).await.unwrap();
        t.status = Status::Done;
        t.started_at = Some(2001);
        t.ended_at = Some(2030);
        t.result = Some("Three sailings: 07:10, 08:40, 10:15.".into());
        t.requests = vec!["req-7".into()];
        st.save_task(&t).await.unwrap();
        let waiting = st.unposted().await.unwrap();
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].result.as_deref(), t.result.as_deref());
        // Posted: the text is gone from the gateway.
        t.posted_at = Some(2031);
        st.save_task(&t).await.unwrap();
        assert_eq!(st.unposted().await.unwrap(), vec![]);
        let kept = &st.tasks("s1", 10).await.unwrap()[0];
        assert_eq!((kept.result.as_deref(), kept.posted_at), (None, Some(2031)));
        assert_eq!(kept.requests, vec!["req-7".to_string()]);
        assert_eq!(st.tasks("s1", 10).await.unwrap().len(), 1, "saved in place");
        // An error is short, and carries no more than its limit.
        let mut f = Task::new("s1", Kind::Check, 3000);
        f.status = Status::Failed;
        f.error = "x".repeat(500);
        st.save_task(&f).await.unwrap();
        let all = st.tasks("s1", 10).await.unwrap();
        assert_eq!(all[0].error.chars().count(), ERROR_MAX);
        assert_eq!(all[0].kind, Kind::Check);
        assert_eq!(st.tasks("s1", 1).await.unwrap().len(), 1);
        assert_eq!(st.tasks("other", 10).await.unwrap(), vec![]);
    }

    #[tokio::test]
    async fn results_wait_in_order_and_a_restart_fails_what_was_running() {
        let st = Store::memory();
        for (due, text) in [(300, "third"), (100, "first"), (200, "second")] {
            let mut t = Task::new("s1", Kind::Run, due);
            t.status = Status::Done;
            t.result = Some(text.into());
            st.save_task(&t).await.unwrap();
        }
        let order: Vec<_> = st
            .unposted()
            .await
            .unwrap()
            .into_iter()
            .map(|t| t.result.unwrap())
            .collect();
        assert_eq!(order, vec!["first", "second", "third"]);
        let mut running = Task::new("s1", Kind::Run, 400);
        running.status = Status::Running;
        st.save_task(&running).await.unwrap();
        assert_eq!(st.interrupted(999).await.unwrap(), 1);
        let t = &st.tasks("s1", 1).await.unwrap()[0];
        assert_eq!(
            (t.status, t.ended_at, t.error.as_str()),
            (Status::Failed, Some(999), "interrupted")
        );
        assert_eq!(st.interrupted(999).await.unwrap(), 0);
        assert!(Status::Failed.ended() && !Status::Running.ended());
    }

    #[tokio::test]
    async fn old_tasks_are_pruned_but_never_a_result_still_waiting() {
        let st = Store::memory();
        let task = |due: u64, result: Option<&str>, status: Status| {
            let mut t = Task::new("s1", Kind::Run, due);
            t.status = status;
            t.ended_at = Some(due + 10);
            t.result = result.map(String::from);
            t
        };
        st.save_task(&task(100, None, Status::Done)).await.unwrap();
        st.save_task(&task(200, Some("waiting"), Status::Done))
            .await
            .unwrap();
        st.save_task(&task(900, None, Status::Nothing))
            .await
            .unwrap();
        let mut running = task(50, None, Status::Running);
        running.ended_at = None;
        st.save_task(&running).await.unwrap();
        assert_eq!(st.prune_tasks(500).await.unwrap(), 1);
        let left: Vec<u64> = st
            .tasks("s1", 10)
            .await
            .unwrap()
            .iter()
            .map(|t| t.due_at)
            .collect();
        assert_eq!(
            left,
            vec![900, 200, 50],
            "the unposted result and the newer task stay"
        );
        assert_eq!(st.prune_tasks(500).await.unwrap(), 0);
    }

    #[tokio::test]
    async fn a_main_chat_is_one_per_person_and_agent() {
        let st = Store::memory();
        assert_eq!(st.main_chat("ana", "anabot").await.unwrap(), None);
        st.set_main_chat("ana", "anabot", "chat-1").await.unwrap();
        st.set_main_chat("ana", "other", "chat-2").await.unwrap();
        assert_eq!(
            st.main_chat("ana", "anabot").await.unwrap().as_deref(),
            Some("chat-1")
        );
        assert_eq!(st.main_chat("ben", "anabot").await.unwrap(), None);
        // Replaced when a post finds it gone.
        st.set_main_chat("ana", "anabot", "chat-3").await.unwrap();
        assert_eq!(
            st.main_chat("ana", "anabot").await.unwrap().as_deref(),
            Some("chat-3")
        );
    }

    #[tokio::test]
    async fn a_store_that_is_down_says_so_and_changes_nothing() {
        let st = Store::broken();
        assert_eq!(
            st.insert(&sample("ana", "s1"), 20).await,
            Err(StoreError::Unavailable)
        );
        assert_eq!(st.get("ana", "s1").await, Err(StoreError::Unavailable));
        assert_eq!(st.list("ana", true).await, Err(StoreError::Unavailable));
        assert_eq!(st.due(1).await, Err(StoreError::Unavailable));
        assert_eq!(st.unposted().await, Err(StoreError::Unavailable));
        assert_eq!(
            st.change("ana", "s1", Change::End).await,
            Err(StoreError::Unavailable)
        );
        assert_eq!(st.main_chat("ana", "a").await, Err(StoreError::Unavailable));
        assert_eq!(StoreError::NotFound.to_string(), "no such schedule");
        assert!(StoreError::Cap(20).to_string().contains("20"));
    }
}
