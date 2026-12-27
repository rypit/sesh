//! Notifications as the person receives them (specs/037 contract §7;
//! L-RUN-017, L-RUN-018, L-CNT-007, L-CNT-017, L-CNT-018): the core's
//! [`Notifier`], which writes every word, applies each person's own
//! settings and hands the result to the ntfy seam ([`Publish`]).
//!
//! - Every word is the core's: who asks (the agent's display name with its
//!   id), which action, that a result was posted; a feature's `Notify` is
//!   its fixed `Words`. No argument, request, result, title or site can be
//!   in one: a [`Notification`] holds none.
//! - An ask's link is its chat's address (or the chats' when it has no
//!   stored chat), never its card's, and carries no secret: an ask is
//!   answered only in the person's signed-in chat (threat model F6). A
//!   posted result's is the chat's address.
//! - Quiet hours (local time, maybe past midnight) hold everything but an
//!   ask and a result the person let ring: when they end, one
//!   notification says how many updates waited, and nothing of what they
//!   are ([`Limited::release`]). The first ask in quiet hours rings
//!   through them: held, it would expire unanswered. Every later ask in
//!   the same quiet hours is held with the rest, so no agent can ring a
//!   person over and over at night (threat model F29); the one that rang
//!   brings them to their chat, where every card waits. A result rings
//!   through them only when the person chose so for what it is about
//!   (`Notification::Posted::rings`).
//! - The results switch and the daily limit silence a posted result's
//!   notification only.

use super::cx::Owner;
use super::data::{self, Pool, Scope};
use super::directory::Directory;
use super::effects::{Notification, Notifier, NotifyDown};
use super::kernel::{Authorised, Clock, Kernel, Refused};
use super::seams::ntfy::{Message, Publish};
use crate::cx::{Actor, AgentId};
use futures_util::future::BoxFuture;
use std::sync::Arc;

/// Where a notification's link points.
#[derive(Clone, Debug, Default)]
pub struct Links {
    /// The chat app, as the phone reaches it (the first of `[gateway]
    /// app_origins`); a chat opens at `#chat=<id>` (specs/123).
    pub chats_base: String,
}

/// One person's notification settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotifySettings {
    /// `HH:MM`, or both empty for none.
    pub quiet_from: String,
    pub quiet_to: String,
    /// The most result notifications a day.
    pub daily_max: i32,
    pub results_on: bool,
}

impl Default for NotifySettings {
    fn default() -> NotifySettings {
        NotifySettings {
            quiet_from: String::new(),
            quiet_to: String::new(),
            daily_max: 10,
            results_on: true,
        }
    }
}

/// `HH:MM` as hour and minute.
pub fn clock(s: &str) -> Option<(i8, i8)> {
    let (h, m) = s
        .split_once(':')
        .filter(|(h, m)| h.len() == 2 && m.len() == 2)?;
    let (h, m) = (h.parse::<i8>().ok()?, m.parse::<i8>().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some((h, m))
}

impl NotifySettings {
    /// Quiet hours are two times or none; the limit is 0 to 1000
    /// (L-OTH-028).
    pub fn valid(&self) -> bool {
        let none = self.quiet_from.is_empty() && self.quiet_to.is_empty();
        let both = clock(&self.quiet_from).is_some() && clock(&self.quiet_to).is_some();
        (none || both) && (0..=1000).contains(&self.daily_max)
    }
}

fn zone(name: &str) -> jiff::tz::TimeZone {
    jiff::tz::TimeZone::get(name).unwrap_or(jiff::tz::TimeZone::UTC)
}

/// When `set`'s quiet hours end, if `now` is inside them: both times are
/// local to `tz`, and a window may run past midnight.
pub fn quiet_until(set: &NotifySettings, now: i64, tz: &jiff::tz::TimeZone) -> Option<i64> {
    let (from, to) = (clock(&set.quiet_from)?, clock(&set.quiet_to)?);
    if from == to {
        return None;
    }
    let local = jiff::Timestamp::from_second(now)
        .ok()?
        .to_zoned_datetime(tz.clone());
    let today = local.date();
    let at = |d: jiff::civil::Date, (h, m): (i8, i8)| {
        d.at(h, m, 0, 0)
            .to_zoned_datetime(tz.clone())
            .ok()
            .map(|z| z.timestamp().as_second())
    };
    let (start, end) = (at(today, from)?, at(today, to)?);
    if from < to {
        (start <= now && now < end).then_some(end)
    } else if now >= start {
        at(today.tomorrow().ok()?, to)
    } else {
        (now < end).then_some(end)
    }
}

fn local_day(now: i64, tz: &jiff::tz::TimeZone) -> String {
    jiff::Timestamp::from_second(now)
        .map(|t| {
            t.to_zoned_datetime(tz.clone())
                .strftime("%Y-%m-%d")
                .to_string()
        })
        .unwrap_or_default()
}

/// The core's notifier: its words, each person's settings, then ntfy.
pub struct Limited {
    pool: Pool,
    publish: Arc<dyn Publish>,
    directory: Arc<dyn Directory>,
    clock: Clock,
    links: Links,
}

/// A person's row as read.
struct Prefs {
    set: NotifySettings,
    /// The person's zone now, where quiet hours and the day are read
    /// (specs/124 FR-014).
    zone: String,
    day: String,
    sent_today: i32,
    held: Vec<String>,
}

impl Limited {
    pub fn new(
        pool: Pool,
        publish: Arc<dyn Publish>,
        directory: Arc<dyn Directory>,
        clock: Clock,
        links: Links,
    ) -> Limited {
        Limited {
            pool,
            publish,
            directory,
            clock,
            links,
        }
    }

    /// The agent as a notification names it: its name (one of a
    /// person's agents has it, ADR 0073 d3), or "Agent <id>" for one no
    /// longer in the agents file.
    fn asker(&self, agent: &AgentId) -> String {
        match self.directory.agent(&agent.0) {
            Some(a) => a.name,
            None => format!("Agent {}", agent.0),
        }
    }

    /// The core's words for `n`, and its kind for quiet hours.
    fn words(&self, n: &Notification) -> (&'static str, Message) {
        let base = |b: &str| b.trim_end_matches('/').to_string();
        match n {
            Notification::Ask {
                agent,
                feature,
                action,
                chat,
                ..
            } => (
                "ask",
                Message {
                    topic: String::new(),
                    title: "Your agent asks for your approval".into(),
                    message: format!(
                        "{} asks to use {feature}.{action}. Open your chat to decide.",
                        self.asker(agent)
                    ),
                    // The chat, never the card: an ask is answered only
                    // there, signed in (threat model F6).
                    link: match (self.links.chats_base.is_empty(), chat) {
                        (true, _) => String::new(),
                        (false, Some(c)) => format!("{}/#chat={c}", base(&self.links.chats_base)),
                        (false, None) => base(&self.links.chats_base),
                    },
                },
            ),
            Notification::Posted { agent, chat, .. } => (
                "posted",
                Message {
                    topic: String::new(),
                    title: "Your agent posted a result".into(),
                    message: format!(
                        "{} posted a result in your chat. Tap to read.",
                        self.asker(agent)
                    ),
                    link: if self.links.chats_base.is_empty() {
                        String::new()
                    } else {
                        format!("{}/#chat={chat}", base(&self.links.chats_base))
                    },
                },
            ),
            Notification::Noted { agent, chat, .. } => (
                "noted",
                Message {
                    topic: String::new(),
                    title: "A note in your chat".into(),
                    message: format!(
                        "sesh left a note in your chat with {}. Tap to read.",
                        self.asker(agent)
                    ),
                    link: if self.links.chats_base.is_empty() {
                        String::new()
                    } else {
                        format!("{}/#chat={chat}", base(&self.links.chats_base))
                    },
                },
            ),
            Notification::Said { words, .. } => (
                "said",
                Message {
                    topic: String::new(),
                    title: "From your agent".into(),
                    message: words.text(),
                    link: base(&self.links.chats_base),
                },
            ),
        }
    }

    async fn prefs(&self, owner: &Owner) -> Result<Prefs, data::Error> {
        let mut conn = self.pool.conn().await?;
        let tx = conn.begin(Scope::owner(owner.as_str())?).await?;
        let r = tx
            .rows()
            .query_opt(
                "SELECT quiet_from, quiet_to, daily_max, results_on, day, sent_today, held \
                 FROM notify_prefs",
                &[],
            )
            .await?;
        let zone = tx.rows().zone().to_string();
        tx.commit().await?;
        Ok(match r {
            Some(r) => Prefs {
                zone,
                set: NotifySettings {
                    quiet_from: r.get("quiet_from"),
                    quiet_to: r.get("quiet_to"),
                    daily_max: r.get("daily_max"),
                    results_on: r.get("results_on"),
                },
                day: r.get("day"),
                sent_today: r.get("sent_today"),
                held: r.get("held"),
            },
            None => Prefs {
                zone,
                set: NotifySettings::default(),
                day: String::new(),
                sent_today: 0,
                held: vec![],
            },
        })
    }

    /// Writes `owner`'s day, count and what waits.
    async fn keep(
        &self,
        owner: &Owner,
        day: &str,
        sent: i32,
        held: &[String],
    ) -> Result<(), data::Error> {
        let mut conn = self.pool.conn().await?;
        let tx = conn.begin(Scope::owner(owner.as_str())?).await?;
        tx.rows()
            .execute(
                "INSERT INTO notify_prefs (owner, day, zone, sent_today, held) \
                 VALUES ($1, $2, current_setting('sesh.zone'), $3, $4) \
                 ON CONFLICT (owner) DO UPDATE SET day = $2, zone = current_setting('sesh.zone'), \
                 sent_today = $3, held = $4",
                &[&owner.0, &day, &sent, &held],
            )
            .await?;
        tx.commit().await
    }

    async fn send_one(&self, n: &Notification) -> Result<(), NotifyDown> {
        let owner = n.owner();
        let Some(user) = self.directory.user(owner.as_str()) else {
            return Ok(());
        };
        let (kind, mut m) = self.words(n);
        m.topic = user.topic;
        let now = self.clock.now();
        let p = self.prefs(owner).await.map_err(|_| NotifyDown)?;
        let tz = zone(&p.zone);
        let result = kind == "posted";
        if result && !p.set.results_on {
            return Ok(());
        }
        // The first ask in quiet hours rings through them: held, it would
        // expire. So does a result of what the person let ring then (a
        // schedule's choice).
        let rings = matches!(n, Notification::Posted { rings: true, .. });
        let first_ask = kind == "ask" && !p.held.iter().any(|k| k == RANG);
        if quiet_until(&p.set, now, &tz).is_some() && !rings {
            let mut held = p.held.clone();
            if first_ask {
                self.publish.publish(&m).await?;
                held.push(RANG.to_string());
            } else {
                held.push(kind.to_string());
            }
            return self
                .keep(owner, &p.day, p.sent_today, &held)
                .await
                .map_err(|_| NotifyDown);
        }
        if result {
            let today = local_day(now, &tz);
            let sent = if p.day == today { p.sent_today } else { 0 };
            if sent >= p.set.daily_max {
                return Ok(());
            }
            self.publish.publish(&m).await?;
            let _ = self.keep(owner, &today, sent + 1, &p.held).await;
            return Ok(());
        }
        self.publish.publish(&m).await
    }

    /// Tells each person whose quiet hours have ended that things waited:
    /// one notification for all of them, saying how many and nothing of
    /// what. How many people were told.
    pub async fn release(&self) -> usize {
        let waiting: Vec<String> = async {
            let mut conn = self.pool.sweep().await?;
            let tx = conn.begin(Scope::all_owners()).await?;
            let rows = tx
                .rows()
                .query("SELECT owner FROM notify_prefs WHERE held <> '{}'", &[])
                .await?;
            tx.commit().await?;
            Ok::<_, data::Error>(rows.iter().map(|r| r.get::<_, String>("owner")).collect())
        }
        .await
        .unwrap_or_default();
        let now = self.clock.now();
        let mut told = 0;
        for name in waiting {
            let owner = Owner(name);
            let Ok(p) = self.prefs(&owner).await else {
                continue;
            };
            let tz = zone(&p.zone);
            if quiet_until(&p.set, now, &tz).is_some() || p.held.is_empty() {
                continue;
            }
            let waited = p.held.iter().filter(|k| *k != RANG).count();
            if waited == 0 {
                // Only the mark of an ask that rang: nothing to tell.
                let _ = self.keep(&owner, &p.day, p.sent_today, &[]).await;
                continue;
            }
            let Some(user) = self.directory.user(owner.as_str()) else {
                let _ = self.keep(&owner, &p.day, p.sent_today, &[]).await;
                continue;
            };
            let message = match waited {
                1 => "One update from your agents is waiting in your chats.".to_string(),
                n => format!("{n} updates from your agents are waiting in your chats."),
            };
            let m = Message {
                topic: user.topic,
                title: "While your notifications were quiet".into(),
                message,
                link: self.links.chats_base.trim_end_matches('/').to_string(),
            };
            // Kept for the next pass if ntfy is down.
            if self.publish.publish(&m).await.is_ok() {
                let _ = self.keep(&owner, &p.day, p.sent_today, &[]).await;
                told += 1;
            }
        }
        told
    }
}

/// The mark, among what quiet hours held, that an ask already rang
/// through them: it is no update, and isn't counted.
const RANG: &str = "ask-rang";

impl Notifier for Limited {
    fn send<'a>(&'a self, n: &'a Notification) -> BoxFuture<'a, Result<(), NotifyDown>> {
        Box::pin(self.send_one(n))
    }
}

impl Kernel {
    /// The person's notification settings, for the person or the
    /// operator; no agent reads them.
    pub async fn notify_settings(&self, who: &Authorised) -> Result<NotifySettings, Refused> {
        let owner = settings_owner(who)?;
        let r = self
            .in_tx(&owner, |rows| {
                Box::pin(async move {
                    rows.query_opt(
                        "SELECT quiet_from, quiet_to, daily_max, results_on FROM notify_prefs",
                        &[],
                    )
                    .await
                })
            })
            .await
            .map_err(|_| unavailable())?;
        Ok(r.map(|r| NotifySettings {
            quiet_from: r.get("quiet_from"),
            quiet_to: r.get("quiet_to"),
            daily_max: r.get("daily_max"),
            results_on: r.get("results_on"),
        })
        .unwrap_or_default())
    }

    /// Sets the person's notification settings: only the person or the
    /// operator; a malformed value changes nothing; audited before and
    /// after, with no value.
    pub async fn set_notify_settings(
        &self,
        who: &Authorised,
        s: NotifySettings,
    ) -> Result<(), Refused> {
        let owner = settings_owner(who)?;
        if !s.valid() {
            return Err(Refused {
                status: 400,
                message: "quiet hours are two times like 22:00 and 07:00, or none; the daily limit is 0 to 1000".into(),
            });
        }
        let mut e = super::audit::Entry::new(
            match who.actor() {
                Actor::Operator { .. } => super::audit::Who::Operator,
                _ => super::audit::Who::Person,
            },
            super::audit::Outcome::Attempted,
        );
        e.owner = Some(owner.0.clone());
        e.feature = Some(super::cards::CORE.into());
        e.action = Some("notify_settings".into());
        let o = owner.0.clone();
        let saved = self.in_tx(&owner, |rows| {
            Box::pin(async move {
                rows.execute(
                    "INSERT INTO notify_prefs (owner, quiet_from, quiet_to, daily_max, results_on) \
                     VALUES ($1, $2, $3, $4, $5) ON CONFLICT (owner) DO UPDATE SET \
                     quiet_from = $2, quiet_to = $3, daily_max = $4, results_on = $5",
                    &[&o, &s.quiet_from, &s.quiet_to, &s.daily_max, &s.results_on],
                )
                .await
            })
        });
        // Its attempt, the save, its outcome: not saved without the first
        // (ADR 0107 d4).
        let r = self
            .audit
            .step(e, saved, |r| {
                let how = if r.is_ok() {
                    super::audit::Outcome::Allowed
                } else {
                    super::audit::Outcome::Failed
                };
                (how, None)
            })
            .await
            .map_err(|_| Refused {
                status: 503,
                message: "the audit log is unavailable; nothing was changed".into(),
            })?;
        r.map(|_| ()).map_err(|_| unavailable())
    }
}

fn unavailable() -> Refused {
    Refused {
        status: 503,
        message: "the database is unavailable; nothing was done".into(),
    }
}

/// Whose settings `who` may read or set: a person's own, or the owner
/// the operator named; never an agent's or the core's.
fn settings_owner(who: &Authorised) -> Result<Owner, Refused> {
    match who.actor() {
        Actor::Person { owner, .. } | Actor::Operator { owner } => Ok(owner.clone()),
        _ => Err(Refused {
            status: 403,
            message: "only the person or the operator sets notifications".into(),
        }),
    }
}

// ---------------------------------------------------------------------------
// A feature's card that shows and sets them

impl crate::cx::Cx<'_> {
    /// The person's notification settings, for a card or the operator's
    /// command that shows them (open question 32): never an agent's.
    pub async fn notify_settings(&self) -> Result<NotifySettings, crate::cx::Refusal> {
        if matches!(self.actor, Actor::Agent { .. }) {
            return Err(crate::cx::Refusal::Invalid(NOT_YOURS));
        }
        let r = self
            .rows
            .query_opt(
                "SELECT quiet_from, quiet_to, daily_max, results_on FROM notify_prefs",
                &[],
            )
            .await?;
        Ok(r.map(|r| NotifySettings {
            quiet_from: r.get("quiet_from"),
            quiet_to: r.get("quiet_to"),
            daily_max: r.get("daily_max"),
            results_on: r.get("results_on"),
        })
        .unwrap_or_default())
    }

    /// Sets them, in the action's own transaction (the kernel audited the
    /// action first): only the person or the operator; a malformed value
    /// changes nothing.
    pub async fn set_notify_settings(&self, s: &NotifySettings) -> Result<(), crate::cx::Refusal> {
        if !matches!(self.actor, Actor::Person { .. } | Actor::Operator { .. }) {
            return Err(crate::cx::Refusal::Invalid(NOT_YOURS));
        }
        if !s.valid() {
            return Err(crate::cx::Refusal::Invalid(BAD_SETTINGS));
        }
        self.rows
            .execute(
                "INSERT INTO notify_prefs (owner, quiet_from, quiet_to, daily_max, results_on) \
                 VALUES ($1, $2, $3, $4, $5) ON CONFLICT (owner) DO UPDATE SET \
                 quiet_from = $2, quiet_to = $3, daily_max = $4, results_on = $5",
                &[
                    &self.owner.as_str(),
                    &s.quiet_from,
                    &s.quiet_to,
                    &s.daily_max,
                    &s.results_on,
                ],
            )
            .await?;
        Ok(())
    }
}

const NOT_YOURS: crate::declare::Words =
    crate::declare::Words::new("Only the person or the operator sets their notifications.");
const BAD_SETTINGS: crate::declare::Words = crate::declare::Words::new(
    "Quiet hours are two times like 22:00 and 07:00, or none; the daily limit is 0 to 1000. Nothing was changed.",
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::probe::PROBE;
    use crate::testing::world::{A1, A2};
    use crate::testing::world::{START, World, world};
    use std::sync::Mutex;

    static REG: &[&crate::declare::Feature] = &[&PROBE];

    #[derive(Default)]
    struct Sent(Mutex<Vec<Message>>);

    impl Publish for Sent {
        fn publish<'a>(&'a self, m: &'a Message) -> BoxFuture<'a, Result<(), NotifyDown>> {
            self.0.lock().unwrap().push(m.clone());
            Box::pin(async { Ok(()) })
        }
    }

    /// The notifier, with each test person's zone Oslo's (specs/124:
    /// quiet hours are read in the person's zone).
    fn limited(w: &World) -> (Limited, Arc<Sent>) {
        let sent = Arc::new(Sent::default());
        let l = Limited::new(
            w.db.pool.clone(),
            sent.clone(),
            w.dir.clone(),
            w.clock.clone(),
            Links {
                chats_base: "http://chat.test".into(),
            },
        );
        (l, sent)
    }

    async fn in_oslo(w: &World) {
        w.db.admin(
            "INSERT INTO whereabouts (owner, zone, zone_from, zone_set) VALUES \
             ('ana', 'Europe/Oslo', 'operator', 0), ('ben', 'Europe/Oslo', 'operator', 0)",
        )
        .await;
    }

    fn ask(owner: &str) -> Notification {
        Notification::Ask {
            owner: Owner(owner.into()),
            agent: AgentId(A1.into()),
            feature: "probe",
            action: "remove",
            ask: "ask1".into(),
            chat: Some("chat-1".into()),
        }
    }

    fn posted(owner: &str) -> Notification {
        Notification::Posted {
            owner: Owner(owner.into()),
            agent: AgentId(A1.into()),
            chat: "chat-1".into(),
            rings: false,
        }
    }

    #[tokio::test]
    async fn a_result_the_person_let_ring_rings_through_quiet_hours_under_the_daily_limit() {
        // L-RUN-017 (a schedule the person let notify them in quiet hours),
        // L-RUN-018
        let w = world(REG, |_| {}).await;
        in_oslo(&w).await;
        let (l, sent) = limited(&w);
        let quiet = NotifySettings {
            quiet_from: "22:00".into(),
            quiet_to: "07:00".into(),
            daily_max: 1,
            ..NotifySettings::default()
        };
        w.kernel
            .set_notify_settings(&w.person("ana"), quiet)
            .await
            .unwrap();
        // 23:00 in Oslo.
        w.clock.set(START + 14 * 3600);
        let rings = Notification::Posted {
            owner: Owner("ana".into()),
            agent: AgentId(A1.into()),
            chat: "chat-1".into(),
            rings: true,
        };
        l.send(&posted("ana")).await.unwrap();
        l.send(&rings).await.unwrap();
        l.send(&rings).await.unwrap();
        let m = sent.0.lock().unwrap().clone();
        assert_eq!(m.len(), 1, "the held one waits, and the limit holds");
        assert_eq!(
            m[0].message,
            "Robin posted a result in your chat. Tap to read."
        );
    }

    #[tokio::test]
    async fn quiet_hours_are_each_persons_in_their_own_zone_and_follow_it() {
        // specs/124 FR-014, T029: the same hours, two zones; a move
        // changes when they fall, and the day's count is that zone's day.
        let w = world(REG, |_| {}).await;
        w.db.admin(
            "INSERT INTO whereabouts (owner, zone, zone_from, zone_set) VALUES \
             ('ana', 'Europe/Oslo', 'operator', 0), ('ben', 'America/New_York', 'operator', 0)",
        )
        .await;
        let (l, sent) = limited(&w);
        let quiet = NotifySettings {
            quiet_from: "22:00".into(),
            quiet_to: "07:00".into(),
            ..NotifySettings::default()
        };
        for who in ["ana", "ben"] {
            w.kernel
                .set_notify_settings(&w.person(who), quiet.clone())
                .await
                .unwrap();
        }
        // 23:00 in Oslo is 17:00 in New York: Ana's waits, Ben's goes.
        w.clock.set(START + 14 * 3600);
        l.send(&posted("ana")).await.unwrap();
        l.send(&posted("ben")).await.unwrap();
        let topics: Vec<String> = sent
            .0
            .lock()
            .unwrap()
            .iter()
            .map(|m| m.topic.clone())
            .collect();
        assert_eq!(topics, ["topic-ben"]);
        let day: Vec<(String, String)> =
            w.db.admin_rows("SELECT day, zone FROM notify_prefs WHERE owner = 'ben'")
                .await
                .iter()
                .map(|r| (r.get(0), r.get(1)))
                .collect();
        assert_eq!(day[0].1, "America/New_York");
        // Ana moves to New York: the same moment is no longer quiet.
        w.db.admin("UPDATE whereabouts SET zone = 'America/New_York' WHERE owner = 'ana'")
            .await;
        l.send(&posted("ana")).await.unwrap();
        assert_eq!(sent.0.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn every_word_is_the_cores_and_an_asks_link_opens_its_chat_with_no_secret() {
        // L-CNT-007, L-CNT-017, L-APR-020, L-ISO-025, L-APR-034 (the
        // link); threat model F6: the alert opens the chat, never the card
        let w = world(REG, |_| {}).await;
        in_oslo(&w).await;
        let (l, sent) = limited(&w);
        l.send(&ask("ana")).await.unwrap();
        l.send(&posted("ana")).await.unwrap();
        w.dir.change(|a, _| a.agents.retain(|x| x.id != A1));
        l.send(&posted("ben")).await.unwrap();
        let m = sent.0.lock().unwrap().clone();
        assert_eq!(m[0].topic, "topic-ana");
        assert_eq!(
            m[0].message,
            "Robin asks to use probe.remove. Open your chat to decide."
        );
        assert_eq!(m[0].link, "http://chat.test/#chat=chat-1");
        assert_eq!(
            m[1].message,
            "Robin posted a result in your chat. Tap to read."
        );
        assert_eq!(m[1].link, "http://chat.test/#chat=chat-1");
        assert_eq!(m[2].topic, "topic-ben", "to its owner's topic only");
        assert!(m[2].message.starts_with(&format!("Agent {A1} ")));
        // An ask with no stored chat opens the chats.
        let temporary = Notification::Ask {
            owner: Owner("ana".into()),
            agent: AgentId(A2.into()),
            feature: "probe",
            action: "remove",
            ask: "ask2".into(),
            chat: None,
        };
        l.send(&temporary).await.unwrap();
        let m = sent.0.lock().unwrap().clone();
        assert_eq!(m[3].link, "http://chat.test");
        assert!(m.iter().all(|x| {
            x.link
                .split('#')
                .nth(1)
                .is_none_or(|f| f.starts_with("chat="))
                && !x.link.contains("/c/core/")
        }));
    }

    #[tokio::test]
    async fn quiet_hours_hold_all_but_an_ask_and_one_notification_follows_them() {
        // L-RUN-017 (the core's half), L-CNT-018, L-RUN-018 (each person's
        // own)
        let w = world(REG, |_| {}).await;
        in_oslo(&w).await;
        let (l, sent) = limited(&w);
        let quiet = NotifySettings {
            quiet_from: "22:00".into(),
            quiet_to: "07:00".into(),
            ..NotifySettings::default()
        };
        w.kernel
            .set_notify_settings(&w.person("ana"), quiet)
            .await
            .unwrap();
        // 23:00 in Oslo.
        w.clock.set(START + 14 * 3600);
        l.send(&posted("ana")).await.unwrap();
        l.send(&Notification::Said {
            owner: Owner("ana".into()),
            agent: None,
            words: crate::declare::Words::new("Something changed."),
        })
        .await
        .unwrap();
        l.send(&ask("ana")).await.unwrap();
        // A later ask in the same quiet hours waits with the rest
        // (threat model F29).
        l.send(&ask("ana")).await.unwrap();
        l.send(&posted("ben")).await.unwrap();
        let topics: Vec<String> = sent
            .0
            .lock()
            .unwrap()
            .iter()
            .map(|m| m.topic.clone())
            .collect();
        assert_eq!(
            topics,
            vec!["topic-ana", "topic-ben"],
            "only the first ask, and ben's"
        );
        assert_eq!(l.release().await, 0, "still quiet");
        // 08:00 the next day: one notification for all three, saying how
        // many.
        w.clock.set(START + 23 * 3600);
        assert_eq!(l.release().await, 1);
        assert_eq!(l.release().await, 0, "once");
        let last = sent.0.lock().unwrap().last().cloned().unwrap();
        assert_eq!(last.topic, "topic-ana");
        assert_eq!(
            last.message,
            "3 updates from your agents are waiting in your chats."
        );
        // The next quiet hours, an ask rings through them again.
        w.clock.set(START + 38 * 3600);
        let before = sent.0.lock().unwrap().len();
        l.send(&ask("ana")).await.unwrap();
        assert_eq!(sent.0.lock().unwrap().len(), before + 1);
    }

    #[tokio::test]
    async fn the_results_switch_and_the_daily_limit_silence_results_only() {
        // L-RUN-018
        let w = world(REG, |_| {}).await;
        in_oslo(&w).await;
        let (l, sent) = limited(&w);
        let one = NotifySettings {
            daily_max: 1,
            ..NotifySettings::default()
        };
        w.kernel
            .set_notify_settings(&w.person("ana"), one)
            .await
            .unwrap();
        for _ in 0..3 {
            l.send(&posted("ana")).await.unwrap();
        }
        l.send(&ask("ana")).await.unwrap();
        assert_eq!(sent.0.lock().unwrap().len(), 2, "one result, and the ask");
        // A new day counts afresh.
        w.clock.set(START + 86_400);
        l.send(&posted("ana")).await.unwrap();
        assert_eq!(sent.0.lock().unwrap().len(), 3);
        let off = NotifySettings {
            results_on: false,
            ..NotifySettings::default()
        };
        w.kernel
            .set_notify_settings(&w.operator("ana").await, off)
            .await
            .unwrap();
        l.send(&posted("ana")).await.unwrap();
        l.send(&ask("ana")).await.unwrap();
        assert_eq!(sent.0.lock().unwrap().len(), 4, "the ask only");
    }

    #[tokio::test]
    async fn only_the_person_or_the_operator_sets_them_and_a_malformed_value_changes_nothing() {
        // L-OTH-028, L-ISO-074 (the core's half), L-RUN-008 (no agent)
        let w = world(REG, |_| {}).await;
        let bad = NotifySettings {
            quiet_from: "22:00".into(),
            ..NotifySettings::default()
        };
        let r = w.kernel.set_notify_settings(&w.person("ana"), bad).await;
        assert_eq!(r.unwrap_err().status, 400);
        let r = w
            .kernel
            .set_notify_settings(&w.agent("a1", 1), NotifySettings::default())
            .await;
        assert_eq!(r.unwrap_err().status, 403);
        assert_eq!(
            w.kernel
                .notify_settings(&w.agent("a1", 1))
                .await
                .unwrap_err()
                .status,
            403
        );
        let s = NotifySettings {
            quiet_from: "21:30".into(),
            quiet_to: "06:15".into(),
            daily_max: 3,
            results_on: true,
        };
        w.kernel
            .set_notify_settings(&w.person("ana"), s.clone())
            .await
            .unwrap();
        assert_eq!(w.kernel.notify_settings(&w.person("ana")).await.unwrap(), s);
        assert_eq!(
            w.kernel.notify_settings(&w.person("ben")).await.unwrap(),
            NotifySettings::default()
        );
        let rows = w.db.audit_rows().await;
        assert!(
            rows.iter()
                .any(|r| r["action"] == "notify_settings" && r["outcome"] == "attempted")
        );
        assert!(
            !json_text(&rows).contains("21:30"),
            "no value in the audit log"
        );
        // Without its audit row nothing is saved (specs/112 FR-019).
        w.db.admin(&format!(
            "REVOKE INSERT ON audit FROM {}",
            crate::testing::ROLE
        ))
        .await;
        let e = w
            .kernel
            .set_notify_settings(&w.person("ana"), NotifySettings::default())
            .await
            .unwrap_err();
        assert_eq!(
            (e.status, e.message.as_str()),
            (503, "the audit log is unavailable; nothing was changed")
        );
        assert_eq!(w.kernel.notify_settings(&w.person("ana")).await.unwrap(), s);
    }

    fn json_text(v: &[serde_json::Value]) -> String {
        serde_json::Value::Array(v.to_vec()).to_string()
    }

    #[test]
    fn quiet_hours_are_local_and_may_run_past_midnight() {
        let tz = zone("Europe/Oslo");
        let s = NotifySettings {
            quiet_from: "22:00".into(),
            quiet_to: "07:00".into(),
            ..NotifySettings::default()
        };
        // 23:00 and 06:00 in Oslo are quiet; 12:00 isn't.
        assert!(quiet_until(&s, START + 14 * 3600, &tz).is_some());
        assert!(quiet_until(&s, START + 21 * 3600, &tz).is_some());
        assert!(quiet_until(&s, START + 3 * 3600, &tz).is_none());
        assert!(quiet_until(&NotifySettings::default(), START, &tz).is_none());
    }
}
