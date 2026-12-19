//! A job's list, in the kernel (specs/100, ADR 0098): a listed change is
//! appended where it would ask; a run's list is closed into one ask when
//! the run ends; the person's yes makes the rows they left ticked.

use super::*;
use crate::core::declare::{About, Described, InJob};
use crate::core::lists::{self, LISTED, ListRow, NewRow};
use std::collections::HashSet;

/// What a list's ask holds as its arguments: how many rows, never a
/// row's content.
fn list_args(n: usize) -> Value {
    json!({ "rows": n })
}

/// A "before" as it is kept: each row's label and value.
fn kept(about: &[Described]) -> Value {
    Value::Array(
        about
            .iter()
            .map(|d| json!({"label": d.label.text(), "value": d.value}))
            .collect(),
    )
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
    /// Whether this call is listed: a change that lists, in a job's run.
    pub(super) fn lists(change: &Change, rec: Option<&Rec>) -> bool {
        change.in_job == InJob::Listed && rec.is_some_and(|r| r.run.source_kind == SourceKind::Job)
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

    /// What a row's change is about now, read by the action's own
    /// `Prompt::about` as the agent that listed it, in a transaction that
    /// is always rolled back; `None` when it can't be read.
    async fn row_about(&self, run: &Run, row: &ListRow) -> Option<Value> {
        // An action that declares nothing to read (an add) has nothing
        // that can change under the person.
        let Some((f, about)) = self.about_of(&row.feature, &row.action) else {
            return Some(json!([]));
        };
        let mut conn = self.pool.conn().await.ok()?;
        let tx = conn.begin(scope(&run.owner).ok()?).await.ok()?;
        let actor = Actor::Agent {
            agent: run.agent.clone(),
            run: run.id,
        };
        let added = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let r = {
            let cx = Cx::new(self, f, &run.owner, &actor, tx.rows(), self.now(), added);
            let mut cx = cx.in_run(run);
            about(&mut cx, row.args.clone().unwrap_or(Value::Null)).await
        };
        let _ = tx.rollback().await;
        r.ok().map(|d| kept(&d))
    }

    /// The action's feature and `Prompt::about`, if it declares one.
    fn about_of(&self, feature: &str, action: &str) -> Option<(&'static Feature, About)> {
        let f = self.registry.iter().copied().find(|f| f.id == feature)?;
        let a = f.actions.iter().find(|a| a.id == action)?;
        let Does::Change(c) = &a.does else {
            return None;
        };
        Some((f, c.ask.prompt()?.about?))
    }

    /// When a job's run ends: its list, if it listed anything, becomes
    /// one ask, entered in the run's record; the person is told once.
    pub(in crate::core) async fn close_list(&self, run: &Run) {
        if run.source_kind != SourceKind::Job {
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
                f.actions
                    .iter()
                    .find(|a| a.id == first.action)
                    .map(|a| (f, a))
            })
        else {
            return;
        };
        let mut befores = Vec::with_capacity(open.len());
        for row in &open {
            befores.push(self.row_about(run, row).await);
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
        let ask = Ask {
            id: ask_id.clone(),
            owner: run.owner.0.clone(),
            agent: run.agent.0.clone(),
            run: run.id.0,
            feature: f.id.into(),
            action: a.id.into(),
            identity: lists::identity(&ask_id),
            created_at: now,
            expires_at: now + self.settings.list_ttl_secs,
            state: "pending".into(),
            reason: None,
            decided_at: None,
            args: Some(list_args(open.len())),
            outcome: None,
            result: None,
            hold_until: None,
            delivered_at: None,
            chosen: None,
        };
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
                        asks::close(
                            &rows,
                            &close_id,
                            "denied",
                            Some("approval channel unavailable"),
                            now,
                        )
                        .await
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
    pub(super) async fn make_list(&self, ask: &Ask, sent: &Value) -> (&'static str, Option<Value>) {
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
        for row in rows.iter().filter(|r| r.state == "listed") {
            let state = if !ticked.contains(&row.place) {
                tally.unticked += 1;
                "unticked"
            } else if row.before.is_some() && self.changed(run.as_ref(), row).await {
                tally.skipped += 1;
                "skipped"
            } else {
                match self.make_row(ask, row).await {
                    Some(c) => {
                        confirms |= c;
                        tally.made += 1;
                        "made"
                    }
                    None => {
                        tally.failed += 1;
                        "failed"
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
        let outcome = if tally.made > 0 { "done" } else { "refused" };
        let line = tally.line();
        let (id, summary) = (ask.id.clone(), line.clone());
        let _ = self
            .in_tx(&owner, |r| {
                Box::pin(async move {
                    runs::settle_ask(&r, &id, outcome, confirms, Some(&summary)).await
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
            Some(r) => self.row_about(r, row).await != row.before,
            None => true,
        }
    }

    /// Makes one row as the agent that listed it: its arguments and its
    /// change's own check again, then its handler; audited as the change
    /// it is, under the list's ask. Whether it was made, and whether its
    /// change confirms.
    async fn make_row(&self, ask: &Ask, row: &ListRow) -> Option<bool> {
        let actor = Actor::Agent {
            agent: AgentId(ask.agent.clone()),
            run: RunId(ask.run),
        };
        let args = row.args.clone().unwrap_or(Value::Null);
        let mut entry = Entry::new(who_of(&actor), Logged::Refused);
        entry.run = Some(ask.run);
        entry.owner = Some(ask.owner.clone());
        entry.feature = Some(row.feature.clone());
        entry.action = Some(row.action.clone());
        entry.args = summarize(&args);
        entry.call = Some(ask.id.clone());
        let checked = async {
            let d = self.derive(&actor)?;
            if d.owner.0 != ask.owner {
                return Err(stop_same(403, "the agent's owner changed"));
            }
            let (f, a) = self.find(&actor, &d, &row.feature, &row.action)?;
            let Does::Change(change) = &a.does else {
                return Err(stop_same(404, "no such action"));
            };
            check_args(a, &args)?;
            if let Some(check) = change.check {
                self.check(&actor, &d.owner, f, check, &args, None).await?;
            }
            Ok((d.owner, f, a, change.confirms))
        }
        .await;
        let (owner, f, a, confirms) = match checked {
            Ok(c) => c,
            Err(Stop::Audit { reason, .. }) => {
                entry.reason = Some(format!(
                    "approved {} row {}, not run: {reason}",
                    ask.id, row.place
                ));
                let _ = self.audit.write(&entry).await;
                return None;
            }
            Err(Stop::Recorded(_)) => return None,
        };
        let note = Some(format!("approved {} row {}", ask.id, row.place));
        self.run(
            &actor,
            &owner,
            f,
            a,
            args,
            Some(ask.id.clone()),
            note,
            &mut entry,
            None,
            Some(super::super::cx::Chosen(json!({}))),
            None,
        )
        .await
        .ok()
        .map(|_| confirms)
    }
}
