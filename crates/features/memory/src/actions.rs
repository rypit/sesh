//! Memory's actions: one handler each, whichever surface reached it (the
//! agent's tool, the person's card, the operator's command). The kernel
//! has authorised the actor, derived the owner, audited a change first
//! and opened the owner's transaction; a handler writes a fact, its
//! history and its index entry together, or nothing.
//!
//! A model call (the search that finds a restated fact) is made before
//! anything is written, never while the handler holds rows it changed.

use super::cards;
use super::store::{self, Fact, Marked};
use super::{KIND, Limits, limits};
use futures_util::future::BoxFuture;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use sesh_gateway_core::cards::model::words::Slot;
use sesh_gateway_core::cx::{Actor, CardRef, Cx, Effect, Outcome, Refusal};
use sesh_gateway_core::declare::{Described, Shows, Words};
use sesh_gateway_core::index::{Options, Put};
use sesh_gateway_core::input::NoArgs;

/// The handler type, as the declaration holds it.
type Run<'a> = BoxFuture<'a, Result<Outcome, Refusal>>;

// -- Arguments: each action's own type, its schema derived from it -----------

/// `remember`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Remember {
    /// The fact, in a sentence.
    #[schemars(length(min = 1, max = 2000))]
    pub fact: String,
    /// Ask for it to join the person's profile (who they are, their family, their home), which you are given on every turn.
    #[serde(default)]
    pub profile: bool,
}

/// `recall`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Recall {
    /// The question.
    #[schemars(length(min = 1, max = 500))]
    pub query: String,
    /// At most this many facts (5 if left out).
    #[schemars(range(min = 1, max = 20))]
    pub limit: Option<u64>,
    /// Leave out the profile's facts.
    #[serde(default)]
    pub beyond_profile: bool,
}

/// One fact, by the id recall or show gave.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ById {
    #[schemars(length(min = 1, max = 20))]
    pub id: String,
}

/// `edit`'s arguments.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    #[schemars(length(min = 1, max = 20))]
    pub id: String,
    /// The fact's new text.
    #[schemars(length(min = 1, max = 2000))]
    pub text: String,
}

fn too_long(l: &Limits) -> Refusal {
    Refusal::Invalid(Words::fill(
        "A memory is 1 to {} characters; nothing was saved.",
        vec![Slot::Num(l.max_chars as i64)],
    ))
}

fn full(l: &Limits) -> Words {
    Words::fill(
        "The profile is full: it holds at most {} facts and {} characters. Take one out first.",
        vec![Slot::Num(l.profile_facts), Slot::Num(l.profile_chars)],
    )
}

/// The fact as recall and the profile give it: its text alone, never who
/// changed it or where.
fn fact_json(f: &Fact) -> Value {
    json!({"id": f.id.to_string(), "fact": f.text, "updated": f.updated, "profile": f.profile})
}

/// Puts fact `f` in the index as it now is: the fact is the passage, its
/// profile mark a short field. Its vector is the core's deferred work.
async fn index(cx: &Cx<'_>, f: &Fact) -> Result<(), Refusal> {
    cx.index
        .put(Put {
            kind: KIND,
            r#ref: &f.id.to_string(),
            title: "",
            fields: json!({"profile": f.profile}),
            body: &f.text,
            ttl: None,
        })
        .await
}

/// Puts fact `id` in the index as the store now has it.
async fn reindex_one(cx: &Cx<'_>, id: i64) -> Result<(), Refusal> {
    match store::get(&cx.rows, id).await? {
        Some(f) => index(cx, &f).await,
        None => cx.index.remove(KIND, &id.to_string()).await.map(|_| ()),
    }
}

/// A question's words, with nothing a phrase: quotes are only characters.
fn words_only(q: &str) -> String {
    q.replace(['"', '“', '”', '„', '«', '»'], " ")
}

/// The words of a text, for comparing two facts.
fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 1)
        .map(String::from)
        .collect()
}

/// Whether `a` and `b` share at least half the words of the shorter one.
/// Closeness in meaning alone never merges two facts: a model scores
/// related but distinct sentences highly, and a false merge loses one.
pub fn restates(a: &str, b: &str) -> bool {
    let (wa, wb) = (words(a), words(b));
    let shorter = wa.len().min(wb.len());
    if shorter == 0 {
        return false;
    }
    let shared = wa.iter().filter(|w| wb.contains(w)).count().min(shorter);
    shared * 2 >= shorter
}

/// The owner's fact that `text` restates: the same text, or one close in
/// meaning that shares most of its words. A search, so a model call:
/// made before anything is written.
async fn restated(cx: &Cx<'_>, l: &Limits, text: &str) -> Result<Option<i64>, Refusal> {
    if let Some(id) = store::same_text(&cx.rows, text).await? {
        return Ok(Some(id));
    }
    let found = cx
        .index
        .search(
            &words_only(text),
            &Options {
                kind: Some(KIND),
                limit: 5,
                min_similarity: Some(l.dedup),
                ..Options::default()
            },
        )
        .await?;
    Ok(found
        .hits
        .iter()
        .find(|h| h.matched.meaning && restates(text, h.passage.as_data()))
        .and_then(|h| h.r#ref.parse().ok()))
}

/// An agent's call in a schedule's or a job's run: nobody is there to
/// see what changes (threat model F8, specs/062). The profile goes in on
/// every turn, so such a run never changes it: it adds facts outside it.
fn unattended(cx: &Cx<'_>) -> bool {
    matches!(cx.actor, Actor::Agent { .. })
        && cx.run.as_ref().is_some_and(|r| r.started_by.is_some())
}

const PROFILE_UNATTENDED: Words = Words::new(
    "That is a fact in the person's profile, which changes only in a chat with them. Nothing was changed.",
);

// -- Asks (specs/071, threat model F8) -----------------------------------------

/// Whether an agent's `remember` asks the person: in a chat, when it asks
/// for the profile or restates a fact in it. Never in another run, where
/// the profile is left alone (specs/062): nobody is there to answer.
pub fn asks_remember<'a>(
    cx: &'a mut Cx<'_>,
    args: Remember,
) -> BoxFuture<'a, Result<bool, Refusal>> {
    Box::pin(async move {
        if unattended(cx) {
            return Ok(false);
        }
        let l = limits(cx);
        let text = args.fact.trim();
        if text.is_empty() || text.chars().count() > l.max_chars {
            return Err(too_long(&l));
        }
        if args.profile {
            return Ok(true);
        }
        Ok(restated_profile(cx, &l, text).await?.is_some())
    })
}

/// The profile fact `text` restates, if it restates one.
async fn restated_profile(cx: &Cx<'_>, l: &Limits, text: &str) -> Result<Option<Fact>, Refusal> {
    Ok(match restated(cx, l, text).await? {
        Some(id) => store::get(&cx.rows, id).await?.filter(|f| f.profile),
        None => None,
    })
}

/// Whether an agent's `forget` asks: in a chat, of a profile fact. In
/// another run the handler refuses it.
pub fn asks_forget<'a>(cx: &'a mut Cx<'_>, args: ById) -> BoxFuture<'a, Result<bool, Refusal>> {
    Box::pin(async move {
        if unattended(cx) {
            return Ok(false);
        }
        let id = store::id_of(&args.id)?;
        Ok(store::get(&cx.rows, id).await?.is_some_and(|f| f.profile))
    })
}

/// What a `remember` ask is about: the fact it would replace, if it
/// restates one, as it is stored.
pub fn about_remember<'a>(
    cx: &'a mut Cx<'_>,
    args: Remember,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let l = limits(cx);
        let Some(id) = restated(cx, &l, args.fact.trim()).await? else {
            return Ok(vec![]);
        };
        let Some(f) = store::get(&cx.rows, id).await? else {
            return Ok(vec![]);
        };
        Ok(vec![Described {
            label: Words::new(if f.profile {
                "Replaces this fact in your profile"
            } else {
                "Replaces this fact"
            }),
            value: f.text,
            kind: Shows::Quote,
        }])
    })
}

/// What a `forget` ask is about: the fact, as it is stored.
pub fn about_forget<'a>(
    cx: &'a mut Cx<'_>,
    args: ById,
) -> BoxFuture<'a, Result<Vec<Described>, Refusal>> {
    Box::pin(async move {
        let id = store::id_of(&args.id)?;
        let f = store::get(&cx.rows, id).await?.ok_or(Refusal::NotFound)?;
        Ok(vec![Described {
            label: Words::new("The fact"),
            value: f.text,
            kind: Shows::Quote,
        }])
    })
}

/// `memory.remember`: saves one fact, or restates the one it repeats.
/// The profile mark: asked for, it is set if the profile has room; an
/// update keeps the one the fact has. Nothing here takes a mark away,
/// unless a longer restatement no longer fits the profile.
pub fn remember<'a>(cx: &'a mut Cx<'_>, args: Remember) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let text = args.fact.trim().to_string();
        if text.is_empty() || text.chars().count() > l.max_chars {
            return Err(too_long(&l));
        }
        let alone = unattended(cx);
        let want = args.profile && !alone;
        // The only model call, before any write.
        let old = restated(cx, &l, &text).await?;
        if let Some(id) = old
            && alone
            && store::get(&cx.rows, id).await?.is_some_and(|f| f.profile)
        {
            return Err(Refusal::Conflict(PROFILE_UNATTENDED));
        }
        let (id, status) = match old {
            Some(id) => {
                store::set_text(&cx.rows, id, &text, cx.now).await?;
                (id, "updated")
            }
            None => {
                if store::count(&cx.rows).await? >= l.max_facts {
                    return Err(Refusal::Conflict(Words::fill(
                        "There are {} memories already; forget some first.",
                        vec![Slot::Num(l.max_facts)],
                    )));
                }
                (store::insert(&cx.rows, &text, cx.now).await?, "added")
            }
        };
        store::record(cx, id, status).await?;
        let mut out = json!({"id": id.to_string(), "status": status});
        let marked = store::get(&cx.rows, id).await?.is_some_and(|f| f.profile);
        let fits = store::profile_size(&cx.rows).await?.1 <= l.profile_chars;
        if marked && !fits {
            store::set_profile(&cx.rows, id, false, l.profile_facts, l.profile_chars).await?;
            store::record(cx, id, "profile_off").await?;
            out["profile"] = json!(false);
            out["profile_full"] = json!(true);
        } else if marked {
            out["profile"] = json!(true);
        } else if want {
            let m =
                store::set_profile(&cx.rows, id, true, l.profile_facts, l.profile_chars).await?;
            if m == (Marked::Done { changed: true }) {
                store::record(cx, id, "profile_on").await?;
            }
            out["profile"] = json!(matches!(m, Marked::Done { .. }));
            if m == Marked::Full {
                out["profile_full"] = json!(true);
            }
        } else {
            out["profile"] = json!(false);
            if args.profile && alone {
                out["profile_unattended"] = json!(true);
            }
        }
        reindex_one(cx, id).await?;
        Ok(Outcome::result(out))
    })
}

/// `memory.recall`: the facts most related to a question, by words and
/// meaning, without the reranker. The facts come from memory's own table:
/// one forgotten is never recalled, whatever the index still holds.
pub fn recall<'a>(cx: &'a mut Cx<'_>, args: Recall) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let found = find(
            cx,
            &l,
            &args.query,
            args.limit.unwrap_or(5) as usize,
            args.beyond_profile,
        )
        .await?;
        Ok(Outcome::result(json!(
            found.iter().map(fact_json).collect::<Vec<_>>()
        )))
    })
}

/// The facts recall finds for `query`.
pub async fn find(
    cx: &Cx<'_>,
    l: &Limits,
    query: &str,
    limit: usize,
    beyond_profile: bool,
) -> Result<Vec<Fact>, Refusal> {
    let found = cx
        .index
        .search(
            &words_only(query),
            &Options {
                kind: Some(KIND),
                limit: limit.clamp(1, 20),
                margin: Some(l.margin),
                min_similarity: Some(l.min_similarity),
                without: beyond_profile.then_some("profile"),
                ..Options::default()
            },
        )
        .await?;
    let ids: Vec<i64> = found
        .hits
        .iter()
        .filter_map(|h| h.r#ref.parse().ok())
        .collect();
    store::by_ids(&cx.rows, &ids).await
}

/// `memory.profile`: the facts given on every turn, oldest first.
pub fn profile<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        let p = store::profile(&cx.rows).await?;
        Ok(Outcome::result(json!(
            p.iter()
                .map(|f| json!({"id": f.id.to_string(), "fact": f.text, "updated": f.updated}))
                .collect::<Vec<_>>()
        )))
    })
}

/// `memory.show`: the person's list card, and what it shows (the profile,
/// then everything else; each fact's id, text and mark). A read, never
/// refused for where it is made: the core says where the card went.
pub fn show<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let facts = store::newest(&cx.rows, l.max_facts).await?;
        let rows = [true, false]
            .iter()
            .flat_map(|p| facts.iter().filter(move |f| f.profile == *p))
            .map(|f| json!({"id": f.id.to_string(), "text": f.text, "profile": f.profile}))
            .collect();
        Ok(Outcome::with(
            sesh_gateway_core::shown::summary(
                vec![("memories", rows)],
                &[("count", json!(facts.len()))],
            ),
            vec![Effect::Show(CardRef::of(super::LIST))],
        ))
    })
}

/// `memory.list`: the operator's list, newest first.
pub fn list<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let facts = store::newest(&cx.rows, l.max_facts).await?;
        Ok(Outcome::result(json!(
            facts.iter().map(fact_json).collect::<Vec<_>>()
        )))
    })
}

/// `memory.forget`: one fact, with its history and its index entry.
pub fn forget<'a>(cx: &'a mut Cx<'_>, args: ById) -> Run<'a> {
    Box::pin(async move {
        let id = store::id_of(&args.id)?;
        if unattended(cx) && store::get(&cx.rows, id).await?.is_some_and(|f| f.profile) {
            return Err(Refusal::Conflict(PROFILE_UNATTENDED));
        }
        if !store::delete(&cx.rows, id).await? {
            return Err(Refusal::NotFound);
        }
        cx.index.remove(KIND, &id.to_string()).await?;
        Ok(Outcome::result(json!({"forgotten": true})).saying(Words::new("Forgotten.")))
    })
}

/// `memory.forget_all`: every fact of the owner's (the operator's).
pub fn forget_all<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        let n = store::delete_all(&cx.rows).await?;
        cx.index.remove_all(Some(KIND)).await?;
        Ok(Outcome::result(json!({"forgotten": n})))
    })
}

/// `memory.edit`: the person's (or the operator's) own words for a fact.
/// The limits and the duplicate rule hold: a text another fact already
/// says makes the two one (the other is kept, and takes this one's place
/// in the profile if there is room). The history says who.
pub fn edit<'a>(cx: &'a mut Cx<'_>, args: Edit) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let id = store::id_of(&args.id)?;
        let text = args.text.trim().to_string();
        if text.is_empty() || text.chars().count() > l.max_chars {
            return Err(too_long(&l));
        }
        let old = store::get(&cx.rows, id).await?.ok_or(Refusal::NotFound)?;
        if let Some(other) = store::same_text(&cx.rows, &text).await?
            && other != id
        {
            store::delete(&cx.rows, id).await?;
            cx.index.remove(KIND, &id.to_string()).await?;
            if old.profile
                && store::set_profile(&cx.rows, other, true, l.profile_facts, l.profile_chars)
                    .await?
                    == (Marked::Done { changed: true })
            {
                store::record(cx, other, "profile_on").await?;
                reindex_one(cx, other).await?;
            }
            return Ok(
                Outcome::result(json!({"merged": other.to_string()})).saying(Words::new(
                    "Another memory already said that, so the two are one now: the other was kept.",
                )),
            );
        }
        if old.text == text {
            return Ok(Outcome::result(json!({"edited": false})));
        }
        store::set_text(&cx.rows, id, &text, cx.now).await?;
        store::record(cx, id, "edited").await?;
        let left = old.profile && store::profile_size(&cx.rows).await?.1 > l.profile_chars;
        if left {
            store::set_profile(&cx.rows, id, false, l.profile_facts, l.profile_chars).await?;
            store::record(cx, id, "profile_off").await?;
        }
        reindex_one(cx, id).await?;
        let o = Outcome::result(json!({"edited": true, "left_profile": left}));
        Ok(if left {
            o.saying(Words::new(
                "Saved. It no longer fits your profile, so it was taken out of it.",
            ))
        } else {
            o.saying(Words::new("Saved."))
        })
    })
}

/// `memory.mark` and `memory.unmark`: the profile mark, set within the
/// bound or cleared. Never an agent's tool: an agent sets a mark only
/// through `remember`, and never clears one.
async fn set_mark(cx: &Cx<'_>, args: &ById, on: bool) -> Result<Outcome, Refusal> {
    let l = limits(cx);
    let id = store::id_of(&args.id)?;
    match store::set_profile(&cx.rows, id, on, l.profile_facts, l.profile_chars).await? {
        Marked::NoSuchFact => Err(Refusal::NotFound),
        Marked::Full => Err(Refusal::Conflict(full(&l))),
        Marked::Done { changed } => {
            if changed {
                store::record(cx, id, if on { "profile_on" } else { "profile_off" }).await?;
                reindex_one(cx, id).await?;
            }
            Ok(Outcome::result(json!({"profile": on})))
        }
    }
}

pub fn mark<'a>(cx: &'a mut Cx<'_>, args: ById) -> Run<'a> {
    Box::pin(async move { set_mark(cx, &args, true).await })
}

pub fn unmark<'a>(cx: &'a mut Cx<'_>, args: ById) -> Run<'a> {
    Box::pin(async move { set_mark(cx, &args, false).await })
}

/// `memory.reindex`: brings the index in step with the facts: missing or
/// stale items put again, orphans removed. How many it changed.
pub fn reindex<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> Run<'a> {
    Box::pin(async move {
        let l = limits(cx);
        let facts = store::newest(&cx.rows, l.max_facts.max(1) * 2).await?;
        let held = cx.index.held(KIND).await?;
        let mut changed = 0;
        for f in &facts {
            let r = f.id.to_string();
            let fresh = held.iter().any(|(h, at)| *h == r && *at >= f.updated_at);
            if !fresh {
                index(cx, f).await?;
                changed += 1;
            }
        }
        for (r, _) in &held {
            if !facts.iter().any(|f| f.id.to_string() == *r) {
                cx.index.remove(KIND, r).await?;
                changed += 1;
            }
        }
        Ok(Outcome::result(json!({"changed": changed})))
    })
}

// -- Hooks ---------------------------------------------------------------------

/// Too slight a message to recall anything for.
fn trivial(text: &str) -> bool {
    let t = text
        .trim()
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    t.chars().count() < 3
        || matches!(
            t.as_str(),
            "ok" | "okay"
                | "thanks"
                | "thank you"
                | "yes"
                | "yep"
                | "nope"
                | "hey"
                | "hello"
                | "bye"
        )
}

/// The most of the profile, and of what recall adds, before a turn.
const RECALLED: usize = 5;

/// Before a turn: the owner's profile, then what recall finds for the
/// person's message beyond it; each fact once, its text alone. The core
/// cuts it to the hook's bound (so recall goes first) and puts it under
/// its untrusted header.
pub fn before_turn<'a>(
    cx: &'a mut Cx<'_>,
    t: sesh_gateway_core::declare::Turn,
) -> BoxFuture<'a, Result<Option<String>, Refusal>> {
    Box::pin(async move {
        let l = limits(cx);
        let mut facts = store::profile(&cx.rows).await?;
        if !trivial(&t.message) {
            for f in find(cx, &l, &t.message, RECALLED, true).await? {
                if !facts.iter().any(|p| p.id == f.id) {
                    facts.push(f);
                }
            }
        }
        if facts.is_empty() {
            return Ok(None);
        }
        let lines: Vec<String> = facts
            .iter()
            .map(|f| {
                let text = f.text.split_whitespace().collect::<Vec<_>>().join(" ");
                format!("- {text} (updated {})", f.updated)
            })
            .collect();
        Ok(Some(lines.join("\n")))
    })
}

/// After a turn in which memories changed: the note, with the counts
/// (facts added, others updated, facts forgotten) and nothing of a fact.
pub fn after_turn<'a>(
    cx: &'a mut Cx<'_>,
    t: sesh_gateway_core::declare::TurnEnded,
) -> BoxFuture<'a, Result<Vec<Effect>, Refusal>> {
    Box::pin(async move {
        let forgotten = t
            .mine
            .iter()
            .filter(|(a, o)| a == "forget" && o == "done")
            .count() as i64;
        let (added, updated) = store::made_in(&cx.rows, t.run.0).await?;
        if (added, updated, forgotten) == (0, 0, 0) {
            return Ok(vec![]);
        }
        Ok(vec![Effect::Note(CardRef::about(
            super::NOTE,
            cards::counts_about((added, updated, forgotten)),
        ))])
    })
}
