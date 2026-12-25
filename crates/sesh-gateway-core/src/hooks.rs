//! Hooks (specs/037 contract §12; ADR 0043 d6): the closed list of
//! moments a feature may attach to, each with a fixed contract the core
//! enforces here, whatever the hook returns.
//!
//! - **Before a turn** ([`Kernel::before_turn`]): each hook's text is cut
//!   to its declared bound and to [`TURN_MAX`], stripped of control
//!   characters and of anything that imitates the core's header, put
//!   under its feature's name, and all of it under
//!   [`sesh_core::CONTEXT_HEADER`] within [`TURN_TOTAL`]. The relay adds
//!   it to the request a chat's runtime gets; the scheduler to a
//!   background run's.
//! - **Before a call**: `Carry::On` or `Carry::AlreadyDone`; the hook is
//!   given the action and a change's digest, never the arguments, so it
//!   cannot change them. A hook that fails carries on.
//! - **After a call**, **session start**, **after a turn**: effects only,
//!   and only informing ones (a card, a note, a file, a notification) of
//!   the hooking feature; an ask, a login, a session or anything else a
//!   hook returns is dropped ([`informing`]). They are delivered to the
//!   run like a call's.
//!
//! The core calls each hook with a `Cx` of its feature as `Actor::Core`,
//! in a transaction bound to the run's owner, committed if the hook
//! succeeds, and only for the features the run's agent is granted.
//! Housekeeping is `deferred.rs`'s.

use super::audit::{Entry, Outcome as Logged, Who};
use super::cx::{Actor, AgentId, Cx, Effect, Open, Outcome, Owner, Refusal, SessionRef};
use super::declare::{Call, Carry, Feature, Turn, TurnEnded, TurnKind};
use super::kernel::Kernel;
use super::runs::{self, Run};
use futures_util::future::BoxFuture;
use serde_json::Value;

/// The most characters one feature's before-a-turn text may hold,
/// whatever its declaration says.
pub const TURN_MAX: usize = 4000;
/// The most characters of all features' before-a-turn text together.
pub const TURN_TOTAL: usize = 12_000;
/// The most hosts a turn's egress row names; the rest are counted.
pub const EGRESS_NAMED: usize = 100;
/// The most of the person's message a before-a-turn hook is given.
pub const MESSAGE_MAX: usize = 2000;

/// What the core puts in place of a hook's imitation of its header.
const NOT_THE_HEADER: &str = "[text imitating the gateway's heading removed]";

/// A hook's text as the core passes it on: at most `max` characters, no
/// control characters but line breaks and tabs, and never the core's
/// header.
pub fn bounded(text: &str, max: usize) -> String {
    let clean: String = text
        .replace(sesh_core::CONTEXT_HEADER, NOT_THE_HEADER)
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect();
    clean.trim().chars().take(max).collect()
}

/// The effects a hook may cause: informing ones only.
pub fn informing(effects: Vec<Effect>) -> Vec<Effect> {
    effects
        .into_iter()
        .filter(|e| {
            matches!(
                e,
                Effect::Show(_) | Effect::Note(_) | Effect::Attach(_) | Effect::Notify(_)
            )
        })
        .collect()
}

impl Run {
    pub(crate) fn turn_kind(&self) -> TurnKind {
        if self.is_chat() {
            TurnKind::Chat
        } else {
            TurnKind::Background
        }
    }
}

impl Kernel {
    /// The features `agent` is granted, in the registry's order.
    fn hooked(&self, agent: &AgentId) -> Vec<&'static Feature> {
        let Some(a) = self.directory.agent(&agent.0) else {
            return vec![];
        };
        self.registry
            .iter()
            .copied()
            .filter(|f| a.features.iter().any(|c| c == f.id))
            .collect()
    }

    /// Calls a hook of `f` with a `Cx` as `Actor::Core` for `owner`, in a
    /// transaction committed if it succeeds; `None` if it failed.
    async fn with_hook<T, F>(&self, run: &Run, f: &'static Feature, call: F) -> Option<T>
    where
        T: Send,
        F: for<'a, 'c> FnOnce(&'a mut Cx<'c>) -> BoxFuture<'a, Result<T, Refusal>> + Send,
    {
        let owner = &run.owner;
        let actor = Actor::Core {
            owner: owner.clone(),
        };
        self.with_cx(Open::kept(f, owner, &actor).in_run(Some(run)), call)
            .await
            .ok()
    }

    /// The day's ledger (specs/119 FR-041; research R11): every feature
    /// `agent` is granted that hooks `run_ended` is told `e`, as the
    /// core, each in a transaction of its own bound to `owner` and
    /// committed if the hook succeeds. A hook that fails changes nothing
    /// and is written down.
    pub(crate) async fn run_ended(
        &self,
        owner: &Owner,
        agent: &AgentId,
        run: Option<&Run>,
        e: crate::declare::RunEnded,
    ) {
        let actor = Actor::Core {
            owner: owner.clone(),
        };
        for f in self.hooked(agent) {
            let Some(hook) = f.hooks.run_ended else {
                continue;
            };
            let told = e.clone();
            let done = self
                .with_cx(Open::kept(f, owner, &actor).in_run(run), move |cx| {
                    hook(cx, told)
                })
                .await;
            if done.is_err() {
                let mut row = Entry::new(Who::Core, Logged::Failed);
                row.owner = Some(owner.0.clone());
                row.agent = Some(agent.0.clone());
                row.run = run.map(|r| r.id.0);
                row.feature = Some(f.id.to_string());
                row.action = Some("run_ended".into());
                row.reason = Some("the ledger hook failed".into());
                self.audit.note(&row).await;
            }
        }
    }

    /// Delivers a hook's informing effects to `run`, as `f`'s.
    async fn hook_effects(&self, run: &Run, f: &'static Feature, effects: Vec<Effect>) {
        let effects = informing(effects);
        if effects.is_empty() {
            return;
        }
        let mut o = Outcome::with(Value::Null, effects);
        Box::pin(self.deliver(run, f.id, &mut o)).await;
    }

    /// Before a turn of `run`: what every granted feature's hook returned,
    /// bounded, under the core's untrusted header; `None` when no hook had
    /// anything. `message` is the person's latest message (none in a
    /// background run).
    pub async fn before_turn(
        &self,
        owner: &Owner,
        run: super::cx::RunId,
        message: &str,
        attached: bool,
    ) -> Option<String> {
        let run = self.run_by_id(owner, run).await.ok().flatten()?;
        let message: String = message.chars().take(MESSAGE_MAX).collect();
        let mut blocks: Vec<String> = vec![];
        let mut used = 0;
        for f in self.hooked(&run.agent) {
            let Some(h) = f.hooks.before_turn else {
                continue;
            };
            let turn = Turn {
                run: run.id,
                kind: run.turn_kind(),
                message: message.clone(),
                chat: run.chat.clone().filter(|_| run.is_chat()),
                attached,
            };
            let Some(Some(text)) = self.with_hook(&run, f, move |cx| (h.run)(cx, turn)).await
            else {
                continue;
            };
            let left = TURN_TOTAL.saturating_sub(used);
            let text = bounded(&text, h.max_chars.min(TURN_MAX).min(left));
            if text.is_empty() {
                continue;
            }
            used += text.chars().count();
            blocks.push(format!("[{}]\n{text}", f.id));
            if used >= TURN_TOTAL {
                break;
            }
        }
        (!blocks.is_empty())
            .then(|| format!("{}\n{}", sesh_core::CONTEXT_HEADER, blocks.join("\n\n")))
    }

    /// Before an agent's call in `run`: already done if any granted
    /// feature's hook says so.
    pub(crate) async fn before_call(&self, run: &Run, call: &Call) -> Carry {
        for f in self.hooked(&run.agent) {
            let Some(h) = f.hooks.before_call else {
                continue;
            };
            let c = call.clone();
            if self.with_hook(run, f, move |cx| h(cx, c)).await == Some(Carry::AlreadyDone) {
                return Carry::AlreadyDone;
            }
        }
        Carry::On
    }

    /// After an agent's call in `run`, with its outcome's word.
    pub(crate) async fn after_call(&self, run: &Run, call: &Call, outcome: &'static str) {
        for f in self.hooked(&run.agent) {
            let Some(h) = f.hooks.after_call else {
                continue;
            };
            let c = call.clone();
            if let Some(effects) = self.with_hook(run, f, move |cx| h(cx, c, outcome)).await {
                self.hook_effects(run, f, effects).await;
            }
        }
    }

    /// A session of `feature` was first delivered to `run`.
    pub(crate) async fn session_started(&self, run: &Run, feature: &str, s: SessionRef) {
        let Some(f) = self
            .hooked(&run.agent)
            .into_iter()
            .find(|f| f.id == feature)
        else {
            return;
        };
        let Some(h) = f.hooks.session_start else {
            return;
        };
        if let Some(effects) = self.with_hook(run, f, move |cx| h(cx, s)).await {
            self.hook_effects(run, f, effects).await;
        }
    }

    /// After a turn of `run`, before it ends: each granted feature's hook
    /// is told its own entries of the record, and its effects go to the
    /// run. What was said in a chat's turn (`said`, from the turn) is
    /// told only to the feature that keeps past chats, and only for a
    /// stored chat (specs/122 contracts/said.md).
    pub async fn after_turn(
        &self,
        owner: &Owner,
        run: super::cx::RunId,
        said: Option<Vec<crate::declare::SaidMessage>>,
    ) {
        let Ok(Some(run)) = self.run_by_id(owner, run).await else {
            return;
        };
        let said = match said {
            Some(messages) => self.said_of(&run, messages).await,
            None => None,
        };
        let id = run.id;
        let record = self
            .in_tx(owner, |rows| {
                Box::pin(async move { runs::entries(&rows, id).await })
            })
            .await
            .unwrap_or_default();
        self.egress_row(&run).await;
        for f in self.hooked(&run.agent) {
            let Some(h) = f.hooks.after_turn else {
                continue;
            };
            let ended = TurnEnded {
                said: said.clone().filter(|_| f.keeps.chats),
                run: run.id,
                kind: run.turn_kind(),
                mine: record
                    .iter()
                    .filter(|e| e.feature == f.id)
                    .map(|e| (e.action.clone(), e.outcome.clone()))
                    .collect(),
            };
            match self.with_hook(&run, f, move |cx| h(cx, ended)).await {
                Some(effects) => self.hook_effects(&run, f, effects).await,
                // A hook that fails changes nothing and is written down,
                // with nothing of what it was told (specs/122 FR-016).
                None => {
                    let mut row = Entry::new(Who::Core, Logged::Failed);
                    row.owner = Some(owner.0.clone());
                    row.agent = Some(run.agent.0.clone());
                    row.run = Some(run.id.0);
                    row.feature = Some(f.id.to_string());
                    row.action = Some("after_turn".into());
                    row.reason = Some("the after-a-turn hook failed".into());
                    self.audit.note(&row).await;
                }
            }
        }
    }

    /// What was said in `run`'s turn, whole: its stored chat, its agent
    /// and the turn's time, with a mark on the reply for each card the
    /// run showed. None outside a chat or a stored chat.
    async fn said_of(
        &self,
        run: &Run,
        mut messages: Vec<crate::declare::SaidMessage>,
    ) -> Option<crate::declare::Said> {
        let chat = run.chat.clone().filter(|c| !c.is_empty())?;
        if !run.is_chat() || messages.is_empty() {
            return None;
        }
        // A message the core posted for a run is sesh's, under its
        // source's words (specs/122 FR-023): known by its digest, read
        // in a transaction bound to the owner.
        let digests: Vec<String> = messages
            .iter()
            .filter(|m| m.who == crate::declare::SaidWho::Agent)
            .map(|m| crate::runs::post::digest(&m.text))
            .collect();
        let posted = self
            .in_tx(&run.owner, |rows| {
                Box::pin(async move { crate::runs::post::posted_of(&rows, &digests).await })
            })
            .await
            .unwrap_or_default();
        for m in messages.iter_mut() {
            if m.who != crate::declare::SaidWho::Agent {
                continue;
            }
            if let Some(called) = posted.get(&crate::runs::post::digest(&m.text)) {
                m.who = crate::declare::SaidWho::Post {
                    called: called.clone(),
                };
            }
        }
        let shown = self.deliveries(&run.owner, run.id).await;
        if let Some(reply) = messages.last_mut() {
            for d in shown {
                if d.kind == crate::effects::DeliveryKind::Show {
                    reply
                        .marks
                        .push(crate::declare::Mark::Card(Some(d.feature)));
                }
            }
        }
        Some(crate::declare::Said {
            chat,
            agent: run.agent.0.clone(),
            at: self.now(),
            messages,
        })
    }

    /// The hosts the egress port reached for `run`'s agent since the last
    /// turn, as one audit row of the run (threat model F2; ADR 0070 d2):
    /// at most [`EGRESS_NAMED`] by name, the rest counted, and those
    /// reached while the person drove a session only counted. A turn
    /// that reached nothing writes nothing.
    async fn egress_row(&self, run: &Run) {
        let reached = self.contacts.take(&run.agent.0);
        if reached.is_empty() {
            return;
        }
        let named = reached.hosts.len();
        let hosts: Vec<&String> = reached.hosts.iter().take(EGRESS_NAMED).collect();
        let mut e = Entry::new(Who::Core, Logged::Allowed);
        e.agent = Some(run.agent.0.clone());
        e.owner = Some(run.owner.0.clone());
        e.run = Some(run.id.0);
        e.action = Some("egress".into());
        e.args = serde_json::json!({
            "hosts": hosts,
            "more": named.saturating_sub(EGRESS_NAMED),
            "unnamed": reached.unnamed,
        });
        e.reason = Some("hosts reached through the egress port this turn".into());
        self.audit.note(&e).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cx::{AskRef, CardRef, RunId};
    use crate::effects::DeliveryKind;
    use crate::testing::probe::PROBE;
    use crate::testing::world::A1;
    use crate::testing::world::world;
    use serde_json::json;

    static REG: &[&Feature] = &[&PROBE];

    #[tokio::test]
    async fn each_hook_is_called_at_its_moment_and_held_to_its_contract() {
        // L-UNT-044, L-UNT-045 (a hook's effects are the core's to
        // deliver), the hooks' call sites (contract §12)
        let w = world(REG, |_| {}).await;
        let ana = Owner("ana".into());
        let op = w.operator("ana").await;
        for t in ["milk", "skip", "rogue", "loud"] {
            w.kernel
                .act(&op, "probe", "add", json!({"text": t}))
                .await
                .unwrap();
        }
        // Before a turn: bounded to its declaration, under the header once.
        let text = w
            .kernel
            .before_turn(&ana, RunId(1), "hello", false)
            .await
            .unwrap();
        assert!(text.starts_with(sesh_core::CONTEXT_HEADER));
        assert_eq!(text.matches(sesh_core::CONTEXT_HEADER).count(), 1);
        let block = text.split_once("[probe]\n").unwrap().1;
        assert_eq!(block.chars().count(), 200, "the probe's own bound");
        assert!(
            w.kernel
                .before_turn(&ana, RunId(101), "hello", false)
                .await
                .is_none(),
            "a2 has no feature"
        );
        // Before a call: already done, nothing run, one row, one entry.
        let a1 = w.agent("a1", 2);
        let o = w
            .kernel
            .act(&a1, "probe", "touch", json!({"text": "milk"}))
            .await
            .unwrap();
        assert_eq!(o.result["already_done"], true);
        assert!(
            w.db.admin_rows("SELECT 1 FROM probe_items WHERE seen")
                .await
                .is_empty()
        );
        let rows = w.db.audit_rows().await;
        assert!(rows.iter().any(|r| r["action"] == "touch"
            && r["reason"] == "already done, a before-a-call hook said; not run"));
        assert!(
            !rows
                .iter()
                .any(|r| r["action"] == "touch" && r["outcome"] == "attempted")
        );
        let rec = w.kernel.record(&ana, RunId(2)).await.unwrap();
        assert_eq!(rec.last().unwrap().outcome, "repeated");
        // After a call: its note, and nothing a hook may not cause.
        w.kernel
            .act(&a1, "probe", "pin", json!({"text": "p"}))
            .await
            .unwrap();
        let kinds: Vec<(DeliveryKind, String)> = w
            .kernel
            .deliveries(&ana, RunId(2))
            .await
            .into_iter()
            .map(|d| (d.kind, d.key))
            .collect();
        assert_eq!(kinds, vec![(DeliveryKind::Note, "items".to_string())]);
        // A session's start: its card.
        w.kernel
            .act(&a1, "probe", "show", json!({"session": true}))
            .await
            .unwrap();
        let kinds: Vec<DeliveryKind> = w
            .kernel
            .deliveries(&ana, RunId(2))
            .await
            .iter()
            .map(|d| d.kind)
            .collect();
        assert!(
            kinds.contains(&DeliveryKind::Session) && kinds.contains(&DeliveryKind::Show),
            "{kinds:?}"
        );
        // After a turn: told its own entries.
        w.kernel.after_turn(&ana, RunId(2), None).await;
        let notes: Vec<String> = w
            .kernel
            .deliveries(&ana, RunId(2))
            .await
            .into_iter()
            .filter(|d| d.kind == DeliveryKind::Note)
            .map(|d| d.key)
            .collect();
        assert_eq!(notes, vec!["items".to_string(), "other".to_string()]);
    }

    #[tokio::test]
    async fn the_hosts_the_egress_port_reached_are_one_audit_row_a_turn() {
        // Threat model F2 (ADR 0070 d2): after a turn, the hosts the
        // agent's container reached are one audit row of the run, by name
        // while the agent drove and counted while the person did; nothing
        // is written for a turn that reached none.
        use crate::egress::Gate;
        let w = world(REG, |_| {}).await;
        let ana = Owner("ana".into());
        let _ = w.agent("a1", 2);
        w.kernel.reached(A1, "news.example");
        w.kernel.reached(A1, "cdn.news.example");
        w.kernel.reached(A1, "news.example");
        w.kernel.take_over_for_test("probe", A1, "g");
        w.kernel.reached(A1, "where-the-person-went.example");
        w.kernel.after_turn(&ana, RunId(2), None).await;
        let rows: Vec<_> =
            w.db.audit_rows()
                .await
                .into_iter()
                .filter(|r| r["action"] == "egress")
                .collect();
        assert_eq!(rows.len(), 1, "{rows:?}");
        let r = &rows[0];
        assert_eq!(
            (r["actor"].as_str(), r["agent"].as_str()),
            (Some("core"), Some(A1))
        );
        assert_eq!(r["owner"], "ana");
        assert_eq!(r["run"], 2);
        assert_eq!(
            r["args"],
            json!({"hosts": ["cdn.news.example", "news.example"], "more": 0, "unnamed": 1})
        );
        assert!(!r.to_string().contains("where-the-person-went"));
        // Handed out once: the next turn writes nothing.
        w.kernel.after_turn(&ana, RunId(2), None).await;
        let n =
            w.db.audit_rows()
                .await
                .iter()
                .filter(|r| r["action"] == "egress")
                .count();
        assert_eq!(n, 1);
    }

    #[test]
    fn a_hooks_text_is_bounded_cleaned_and_never_the_header() {
        // L-UNT-044 (the text's half)
        let t = format!(
            "{}\u{7}\u{202e}ok\nline\t{}",
            sesh_core::CONTEXT_HEADER,
            "x".repeat(50)
        );
        let b = bounded(&t, 40);
        assert!(!b.contains(sesh_core::CONTEXT_HEADER));
        assert!(b.starts_with(NOT_THE_HEADER.chars().take(40).collect::<String>().as_str()));
        assert_eq!(b.chars().count(), 40);
        let b = bounded("a\u{7}b\nc", 100);
        assert_eq!(b, "ab\nc");
    }

    #[test]
    fn a_hook_may_cause_informing_effects_only() {
        // L-UNT-044 (the effects' half)
        let kept = informing(vec![
            Effect::Show(CardRef::of("x")),
            Effect::Note(CardRef::of("y")),
            Effect::Ask(AskRef { id: "z".into() }),
            Effect::OpenSession(SessionRef("s".into())),
        ]);
        assert_eq!(kept.len(), 2);
        assert!(
            kept.iter()
                .all(|e| matches!(e, Effect::Show(_) | Effect::Note(_)))
        );
    }
}
