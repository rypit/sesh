//! Seam: the only module that reaches the approval channel (ntfy;
//! specs/004 research.md R3). The gateway writes every word; the link's
//! secret is in its URL fragment.

use anyhow::{Result, bail};
use serde_json::json;
use sesh_core::util::Locked;
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    /// The owner's approval topic (specs/005 research.md R2).
    pub topic: String,
    pub title: String,
    pub message: String,
    /// The approval page, with the secret in the fragment.
    pub link: String,
}

pub enum Notifier {
    Ntfy {
        base: String,
        user: String,
        password: String,
        http: reqwest::Client,
    },
    /// For tests: records notes, or fails every send when `broken`.
    Memory {
        sent: Mutex<Vec<Note>>,
        broken: bool,
    },
}

impl Notifier {
    pub fn ntfy(base: &str, user: &str, password: &str) -> Result<Self> {
        Ok(Notifier::Ntfy {
            base: base.trim_end_matches('/').to_string(),
            user: user.to_string(),
            password: password.to_string(),
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .build()?,
        })
    }

    pub fn memory() -> Self {
        Notifier::Memory {
            sent: Mutex::default(),
            broken: false,
        }
    }

    pub fn broken() -> Self {
        Notifier::Memory {
            sent: Mutex::default(),
            broken: true,
        }
    }

    /// The ntfy publish body (contracts/approvals.md).
    /// A note with no link has no action.
    pub fn body(topic: &str, n: &Note) -> serde_json::Value {
        let mut b = json!({
            "topic": topic,
            "title": n.title,
            "message": n.message,
            "priority": 4,
        });
        if !n.link.is_empty() {
            b["actions"] =
                json!([{"action": "view", "label": "Review", "url": n.link, "clear": true}]);
        }
        b
    }

    pub async fn send(&self, n: &Note) -> Result<()> {
        match self {
            Notifier::Memory { sent, broken } => {
                if *broken {
                    bail!("approval channel unavailable");
                }
                sent.locked().push(n.clone());
                Ok(())
            }
            Notifier::Ntfy {
                base,
                user,
                password,
                http,
            } => {
                let topic = &n.topic;
                if topic.is_empty() {
                    bail!("no approval topic configured");
                }
                let r = http
                    .post(format!("{base}/"))
                    .basic_auth(user, Some(password))
                    .json(&Self::body(topic, n))
                    .send()
                    .await?;
                if !r.status().is_success() {
                    bail!("ntfy answered {}", r.status());
                }
                Ok(())
            }
        }
    }

    pub fn sent(&self) -> Vec<Note> {
        match self {
            Notifier::Memory { sent, .. } => sent.locked().clone(),
            Notifier::Ntfy { .. } => Vec::new(),
        }
    }
}

/// What a scheduled run's notification is about (specs/022 FR-024,
/// FR-007a, FR-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheduled {
    /// A run's result was posted.
    Result,
    /// A schedule paused after failing.
    Paused,
    /// A schedule ends within a week, and can be extended.
    Extend,
}

/// When `set`'s quiet hours end, if `now` is inside them: both times are
/// local to `tz`, and a window may run past midnight.
pub fn quiet_until(
    set: &crate::schedule::store::NotifySettings,
    now: u64,
    tz: &jiff::tz::TimeZone,
) -> Option<u64> {
    use crate::schedule::store::clock;
    let (from, to) = (clock(&set.quiet_from)?, clock(&set.quiet_to)?);
    if from == to {
        return None;
    }
    let local = jiff::Timestamp::from_second(now as i64)
        .ok()?
        .to_zoned_datetime(tz.clone());
    let today = local.date();
    let at = |d: jiff::civil::Date, (h, m): (i8, i8)| {
        d.at(h, m, 0, 0)
            .to_zoned_datetime(tz.clone())
            .ok()
            .map(|z| z.timestamp().as_second() as u64)
    };
    let (start, end) = (at(today, from)?, at(today, to)?);
    if from < to {
        // The same day: 13:00 to 15:00.
        (start <= now && now < end).then_some(end)
    } else if now >= start {
        // Past midnight, and it is evening: until tomorrow's end.
        at(today.tomorrow().ok()?, to)
    } else {
        // Past midnight, and it is early morning: until today's end.
        (now < end).then_some(end)
    }
}

/// The local day `now` falls on, for the daily count.
fn local_day(now: u64, tz: &jiff::tz::TimeZone) -> String {
    jiff::Timestamp::from_second(now as i64)
        .map(|t| {
            t.to_zoned_datetime(tz.clone())
                .strftime("%Y-%m-%d")
                .to_string()
        })
        .unwrap_or_default()
}

/// What became of a scheduled run's notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    Sent,
    /// Held until the owner's quiet hours end.
    Held,
    /// Not sent: results are off, or today's limit is reached.
    Dropped,
}

/// The one path every notification from a scheduled run takes (specs/022
/// research R11), so a person's own settings apply in one place:
///
/// - inside their quiet hours it is held, unless they marked the
///   schedule as allowed to notify then; one notification follows when
///   the quiet hours end ([`release`]);
/// - a result isn't sent when results are off, or past the daily limit.
///
/// It is content-free (ADR 0016): the agent's name, what happened, and a
/// link to the chat; never a schedule's name, its request or a result.
pub async fn scheduled(
    gw: &crate::Gateway,
    s: &crate::schedule::store::Schedule,
    what: Scheduled,
    chat: &str,
) -> Sent {
    let agent = &s.agent;
    let (kind, title, message) = match what {
        Scheduled::Result => (
            "result",
            "Your agent posted a result",
            format!("{agent} posted a scheduled result. Tap to read."),
        ),
        Scheduled::Paused => (
            "paused",
            "A schedule was paused",
            format!("One of {agent}'s schedules was paused. Tap to see why."),
        ),
        Scheduled::Extend => (
            "extend",
            "A schedule is about to end",
            format!("One of {agent}'s schedules ends within a week. Tap to keep it."),
        ),
    };
    background(
        gw,
        &s.owner,
        s.loud,
        what == Scheduled::Result,
        (kind, title, &message),
        chat,
    )
    .await
}

/// What a long task tells its owner (specs/023 FR-023).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskNote {
    Finished,
    Stopped,
    /// It waits for something only the person can give (a login).
    NeedsYou,
}

/// A content-free notification about one of `owner`'s long tasks, under
/// their quiet hours and limits. A finished task counts as a result.
pub async fn task(
    gw: &crate::Gateway,
    owner: &str,
    agent: &str,
    what: TaskNote,
    chat: &str,
) -> Sent {
    // Named as the person knows the agent, then its id, as an approval
    // names it (specs/024 FR-003, specs/034 FR-015).
    let shown = crate::approvals::display_name(&gw.agents, agent);
    let agent = crate::approvals::asker(shown.as_deref(), agent);
    let (kind, title, message) = match what {
        TaskNote::Finished => (
            "result",
            "Your agent finished a task",
            format!("{agent} finished a background task. Tap to read."),
        ),
        TaskNote::Stopped => (
            "paused",
            "A task stopped",
            format!("A background task by {agent} stopped. Tap to see why."),
        ),
        TaskNote::NeedsYou => (
            "approval",
            "Your agent needs you",
            format!("A background task by {agent} is waiting for you. Tap to see."),
        ),
    };
    background(
        gw,
        owner,
        false,
        what == TaskNote::Finished,
        (kind, title, &message),
        chat,
    )
    .await
}

/// Sends, holds or drops one notification about background work for
/// `owner`: `loud` work rings through quiet hours, and a `result` obeys
/// the owner's switch and daily limit.
async fn background(
    gw: &crate::Gateway,
    owner: &str,
    loud: bool,
    result: bool,
    (kind, title, message): (&str, &str, &str),
    chat: &str,
) -> Sent {
    let Some(user) = gw.users.get(owner) else {
        return Sent::Dropped;
    };
    let now = crate::approvals::now();
    let tz = crate::schedule::time_zone(gw.settings.time_zone.as_deref());
    let set = gw
        .schedules
        .notify_settings(owner)
        .await
        .unwrap_or_default();
    if result && !set.results_on {
        return Sent::Dropped;
    }
    if !loud && quiet_until(&set, now, &tz).is_some() {
        let _ = gw.schedules.hold(owner, kind, now).await;
        return Sent::Held;
    }
    if result
        && gw
            .schedules
            .count_result(owner, &local_day(now, &tz), set.daily_max)
            .await
            == Ok(false)
    {
        return Sent::Dropped;
    }
    let _ = gw
        .notifier
        .send(&Note {
            topic: user.topic,
            title: title.to_string(),
            message: message.to_string(),
            link: format!(
                "{}/c/{chat}",
                gw.settings.schedules.chat_url.trim_end_matches('/')
            ),
        })
        .await;
    Sent::Sent
}

/// For an approval request `agent` is asking now: when the owner's quiet
/// hours end, if the request comes from a scheduled run of a schedule
/// that isn't allowed to notify in them (FR-025a). Its notification is
/// then held, and the request stays open from that moment. A request
/// asked during a chat turn the person started is never held (FR-025c).
pub async fn approval_held_until(
    gw: &crate::Gateway,
    owner: &str,
    agent: &str,
    now: u64,
) -> Option<u64> {
    let run = gw.runs.of(agent)?;
    if gw.turns.agent_busy(agent) {
        return None;
    }
    let s = gw.schedules.by_id(&run.schedule).await.ok()?;
    if s.loud || s.owner != owner {
        return None;
    }
    let set = gw.schedules.notify_settings(owner).await.ok()?;
    let tz = crate::schedule::time_zone(gw.settings.time_zone.as_deref());
    let until = quiet_until(&set, now, &tz)?;
    let _ = gw.schedules.hold(owner, "approval", now).await;
    Some(until)
}

/// Tells each person whose quiet hours have ended that things waited:
/// one notification for all of them, which says how many and whether an
/// approval is among them, and nothing of what they are.
pub async fn release(gw: &crate::Gateway, now: u64) -> usize {
    let Ok(held) = gw.schedules.held().await else {
        return 0;
    };
    let tz = crate::schedule::time_zone(gw.settings.time_zone.as_deref());
    let mut told = 0;
    for (owner, kinds) in held {
        let set = gw
            .schedules
            .notify_settings(&owner)
            .await
            .unwrap_or_default();
        if quiet_until(&set, now, &tz).is_some() {
            continue;
        }
        let Some(user) = gw.users.get(&owner) else {
            let _ = gw.schedules.release(&owner).await;
            continue;
        };
        let approvals = kinds.iter().filter(|k| *k == "approval").count();
        let message = match (kinds.len(), approvals) {
            (1, 0) => "One update from your agents is waiting in your chats.".to_string(),
            (n, 0) => format!("{n} updates from your agents are waiting in your chats."),
            (n, a) => format!(
                "{n} updates from your agents are waiting in your chats; {a} of them ask for your approval."
            ),
        };
        let sent = gw
            .notifier
            .send(&Note {
                topic: user.topic,
                title: "While your notifications were quiet".to_string(),
                message,
                link: gw.settings.schedules.chat_url.clone(),
            })
            .await;
        // Kept for the next pass if the channel is down.
        if sent.is_ok() {
            let _ = gw.schedules.release(&owner).await;
            told += 1;
        }
    }
    told
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn publish_body_has_one_view_action() {
        let n = Note {
            topic: "t".into(),
            title: "Approve".into(),
            message: "m".into(),
            link: "http://x/approve/1#s".into(),
        };
        let b = Notifier::body("t", &n);
        assert_eq!(b["topic"], "t");
        assert_eq!(b["actions"].as_array().unwrap().len(), 1);
        assert_eq!(b["actions"][0]["action"], "view");
        assert_eq!(b["actions"][0]["url"], "http://x/approve/1#s");
        let plain = Note {
            link: String::new(),
            ..n
        };
        assert!(Notifier::body("t", &plain).get("actions").is_none());
    }

    #[tokio::test]
    async fn memory_records_and_broken_fails() {
        let m = Notifier::memory();
        let n = Note {
            topic: "t".into(),
            title: "t".into(),
            message: "m".into(),
            link: "l".into(),
        };
        m.send(&n).await.unwrap();
        assert_eq!(m.sent(), vec![n.clone()]);
        assert!(Notifier::broken().send(&n).await.is_err());
    }
}
