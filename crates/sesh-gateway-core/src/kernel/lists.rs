//! A job's list, in the kernel (specs/100, ADR 0098): a listed change is
//! appended where it would ask; a run's list is closed into one ask when
//! the run ends; the person's yes makes the rows they left ticked.

use super::*;
use crate::declare::{Before, InStep, Now};
use crate::lists::{self, LISTED, ListRow, NewRow};
use std::collections::HashSet;

/// What a list's ask holds as its arguments: how many rows, never a
/// row's content.
fn list_args(n: usize) -> Value {
    json!({ "rows": n })
}

/// A "before" as it is kept: the row's name and each field's value now.
fn kept(now: &Now) -> Value {
    json!({ "title": now.title, "fields": now.fields })
}

/// Where a made row ended, as the list's count says it.
#[derive(Default)]
struct Tally {
    made: u32,
    skipped: u32,
    failed: u32,
    unticked: u32,
}

impl Tally {
    fn line(&self) -> String {
        let total = self.made + self.skipped + self.failed + self.unticked;
        format!(
            "Made {} of {total} listed changes; {} left unticked, {} skipped because what they change had changed, {} failed or refused.",
            self.made, self.unticked, self.skipped, self.failed
        )
    }
}

impl Kernel {
    /// Whether this call is listed: a change that lists, in a sitting
    /// of a feature whose sittings list.
    pub(super) fn lists(&self, change: &Change, rec: Option<&Rec>) -> bool {
        matches!(change.in_step, InStep::Listed(_))
            && rec.is_some_and(|r| self.sittings_of(&r.run).is_some_and(|(_, s)| s.lists))
    }

    /// Appends the call to its run's list: audited once, never run.
    pub(super) async fn list_row(
        &self,
        owner: &Owner,
        f: &'static Feature,
        a: &'static Action,
        args: &Value,
        entry: &mut Entry,
        rec: &mut Option<Rec>,
    ) -> Result<Pass, Stop> {
        let unavailable = |_| stop(503, APPROVALS_DOWN, "approvals unavailable");
        let Some(r) = rec.as_ref() else {
            return Err(stop(503, APPROVALS_DOWN, "a list needs a run"));
        };
        let digest = r
            .digest
            .clone()
            .unwrap_or_else(|| runs::digest(f.id, a.id, args));
        let (run, job) = (r.run.id.0, r.run.source.clone());
        let read = digest.clone();
        let (have, same) = self
            .in_tx(owner, |rows| {
                Box::pin(async move { lists::count(&rows, run, &read).await })
            })
            .await
            .map_err(unavailable)?;
        let listed = |n: i64| {
            Pass::Answer(Outcome::result(
                json!({"listed": true, "rows": n, "note": LISTED}),
            ))
        };
        if same.is_some() {
            mark_written(rec);
            return Ok(listed(have));
        }
        let max = self.settings.list_max;
        if have >= max {
            return Err(stop(
                429,
                format!(
                    "this sitting's list is full ({max} changes); make the rest in another step"
                ),
                "list full",
            ));
        }
        let mut asked = entry.clone();
        asked.outcome = Logged::Asked;
        asked.reason = Some("listed in the job's list".into());
        if self.audit.write(&asked).await.is_err() {
            return Err(Stop::Recorded(refused(
                503,
                "the audit log is unavailable; nothing was listed",
            )));
        }
        let (o, now, args) = (owner.0.clone(), self.now(), args.clone());
        let n = self
            .in_tx(owner, |rows| {
                Box::pin(async move {
                    lists::insert(
                        &rows,
                        &NewRow {
                            owner: &o,
                            run,
                            job: &job,
                            feature: f.id,
                            action: a.id,
                            args: &args,
                            digest: &digest,
                            at: now,
                        },
                    )
                    .await
                })
            })
            .await
            .map_err(unavailable)?;
        mark_written(rec);
        Ok(listed(n))
    }

    /// What a row changes now, read by its action's listing as the agent
    /// that listed it, in a transaction that is always rolled back;
    /// `None` when it can't be read.
    async fn row_now(&self, run: &Run, row: &ListRow) -> Option<Value> {
        let (f, before) = self.before_of(&row.feature, &row.action)?;
        let actor = Actor::Agent {
            agent: run.agent.clone(),
            run: run.id,
        };
        let args = row.args.clone().unwrap_or(Value::Null);
        self.with_cx(
            Open::read(f, &run.owner, &actor).in_run(Some(run)),
            move |cx| before(cx, args),
        )
        .await
        .ok()
        .map(|n| kept(&n))
    }

    /// The action's feature and its listing's reader.
    fn before_of(&self, feature: &str, action: &str) -> Option<(&'static Feature, Before)> {
        let f = self.registry.iter().copied().find(|f| f.id == feature)?;
        let a = f.offers.actions.iter().find(|a| a.id == action)?;
        match &a.does {
            Does::Change(c) => match c.in_step {
                InStep::Listed(l) => Some((f, l.before)),
                _ => None,
            },
            Does::Read => None,
        }
    }

    /// When a sitting that lists ends: its list, if it listed anything,
    /// becomes one ask, entered in the run's record; the person is told
    /// once.
    pub(crate) async fn close_list(&self, run: &Run) {
        if !self.sittings_of(run).is_some_and(|(_, s)| s.lists) {
            return;
        }
        let id = run.id.0;
        let open = self
            .in_tx(&run.owner, |rows| {
                Box::pin(async move { lists::open(&rows, id).await })
            })
            .await
            .unwrap_or_default();
        let Some(first) = open.first() else {
            return;
        };
        let Some((f, a)) = self
            .registry
            .iter()
            .copied()
            .find(|f| f.id == first.feature)
            .and_then(|f| {
                f.offers
                    .actions
                    .iter()
                    .find(|a| a.id == first.action)
                    .map(|a| (f, a))
            })
        else {
            return;
        };
        let mut befores = Vec::with_capacity(open.len());
        for row in &open {
            befores.push(self.row_now(run, row).await);
        }
        let now = self.now();
        let ask_id = asks::new_id();
        let mut e = Entry::new(Who::Agent(run.agent.0.clone()), Logged::Asked);
        e.owner = Some(run.owner.0.clone());
        e.run = Some(run.id.0);
        e.feature = Some(f.id.into());
        e.action = Some(a.id.into());
        e.call = Some(ask_id.clone());
        e.args = summarize(&list_args(open.len()));
        e.reason = Some(format!("ask {ask_id}: a list of {} changes", open.len()));
        if self.audit.write(&e).await.is_err() {
            return;
        }
        let ask = Ask::new(asks::New {
            id: ask_id.clone(),
            owner: run.owner.0.clone(),
            agent: run.agent.0.clone(),
            run: run.id.0,
            feature: f.id.into(),
            action: a.id.into(),
            identity: lists::identity(&ask_id),
            created_at: now,
            expires_at: now + self.settings.list_ttl_secs,
            args: list_args(open.len()),
            seen: None,
        });
        let waiting = runs::Entry {
            run: run.id,
            at: now,
            feature: f.id.into(),
            action: a.id.into(),
            does: "change".into(),
            outcome: "asked".into(),
            confirms: false,
            digest: None,
            summary: None,
            ask: Some(ask_id.clone()),
            made: None,
        };
        let owner = run.owner.0.clone();
        let made = self
            .in_tx(&run.owner, |rows| {
                Box::pin(async move {
                    asks::insert(&rows, &ask).await?;
                    runs::add_entry(&rows, &owner, &waiting).await?;
                    for (row, before) in open.iter().zip(&befores) {
                        lists::close(&rows, row.id, &ask.id, before.as_ref()).await?;
                    }
                    Ok(())
                })
            })
            .await;
        if made.is_err() {
            return;
        }
        let note = AskNote {
            id: ask_id.clone(),
            owner: run.owner.clone(),
            agent: run.agent.clone(),
            feature: f.id,
            action: a.id,
            chat: run.chat.clone(),
        };
        if self.channel.ask(&note).await.is_err() {
            let close_id = ask_id.clone();
            let _ = self
                .in_tx(&run.owner, |rows| {
                    Box::pin(async move {
                        asks::deny(&rows, &close_id, "approval channel unavailable", now).await
                    })
                })
                .await;
            return;
        }
        let d = super::super::effects::Delivery {
            kind: super::super::effects::DeliveryKind::Ask,
            feature: f.id.to_string(),
            key: ask_id,
        };
        let _ = self.add_delivery(run, &d, false).await;
    }

    /// The rows the person left ticked, from what the card sent: every
    /// row whose "before" was read when nothing was sent.
    fn ticked(rows: &[ListRow], sent: &Value) -> HashSet<i32> {
        match sent.get("rows").and_then(Value::as_array) {
            Some(picked) => {
                let places: HashSet<i32> = rows.iter().map(|r| r.place).collect();
                picked
                    .iter()
                    .filter_map(|v| match v {
                        Value::String(s) => s.parse().ok(),
                        Value::Number(n) => n.as_i64().and_then(|n| i32::try_from(n).ok()),
                        _ => None,
                    })
                    .filter(|p| places.contains(p))
                    .collect()
            }
            None => rows
                .iter()
                .filter(|r| r.before.is_some())
                .map(|r| r.place)
                .collect(),
        }
    }

    /// Makes an approved list: each ticked row in order, as the agent
    /// that listed it, through the change's checks and audit, with no
    /// model. A row whose "before" is not what the person saw is skipped.
    /// The list's entry in the sitting's record is settled `done` when
    /// at least one row was made.
    pub(super) async fn make_list(&self, ask: &Ask, sent: &Value) -> (Ending, Option<Value>) {
        let owner = Owner(ask.owner.clone());
        let read = ask.id.clone();
        let rows = self
            .in_tx(&owner, |r| {
                Box::pin(async move { lists::of_ask(&r, &read).await })
            })
            .await
            .unwrap_or_default();
        let run = self
            .run_of(&owner, &AgentId(ask.agent.clone()), RunId(ask.run), true)
            .await
            .ok();
        let ticked = Self::ticked(&rows, sent);
        let mut tally = Tally::default();
        let mut confirms = false;
        for row in rows.iter().filter(|r| r.state == lists::State::Listed) {
            let state = if !ticked.contains(&row.place) {
                tally.unticked += 1;
                lists::State::Unticked
            } else if row.before.is_some() && self.changed(run.as_ref(), row).await {
                tally.skipped += 1;
                lists::State::Skipped
            } else {
                let ran = self
                    .stored(Stored {
                        owner: &ask.owner,
                        agent: &ask.agent,
                        run: ask.run,
                        feature: &row.feature,
                        action: &row.action,
                        args: row.args.clone().unwrap_or(Value::Null),
                        // Audited as the change it is, under the list's ask.
                        call: &ask.id,
                        note: format!("approved {} row {}", ask.id, row.place),
                        chosen: Some(super::super::cx::Chosen(json!({}))),
                        confirmed: None,
                        settles: Settles::Nothing,
                    })
                    .await;
                match ran.ending {
                    // Answered "connect first" counts as made, as found
                    // (ADR 0107, left as found).
                    Ending::Done | Ending::Waiting => {
                        confirms |= ran.confirms;
                        tally.made += 1;
                        lists::State::Made
                    }
                    Ending::Refused | Ending::Failed | Ending::Unknown => {
                        tally.failed += 1;
                        lists::State::Failed
                    }
                }
            };
            let (id, now) = (row.id, self.now());
            let _ = self
                .in_tx(&owner, |r| {
                    Box::pin(async move { lists::end(&r, id, state, now).await })
                })
                .await;
        }
        let outcome = if tally.made > 0 {
            Ending::Done
        } else {
            Ending::Refused
        };
        let line = tally.line();
        let (id, summary) = (ask.id.clone(), line.clone());
        let _ = self
            .in_tx(&owner, |r| {
                Box::pin(async move {
                    runs::settle_ask(&r, &id, outcome.as_str(), confirms, Some(&summary), None)
                        .await
                })
            })
            .await;
        (
            outcome,
            Some(json!({
                "made": tally.made,
                "skipped": tally.skipped,
                "failed": tally.failed,
                "unticked": tally.unticked,
                "note": line,
            })),
        )
    }

    /// Whether what a row changes is no longer what the person saw.
    async fn changed(&self, run: Option<&Run>, row: &ListRow) -> bool {
        match run {
            Some(r) => self.row_now(r, row).await != row.before,
            None => true,
        }
    }
}
