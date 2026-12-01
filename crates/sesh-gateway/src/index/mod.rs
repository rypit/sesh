//! The index (specs/027, ADR 0034): everything a person has that can be
//! found, in the gateway's own database, one owner per row. A feature
//! hands its items to [`Index::put`] and takes them back with
//! [`Index::remove`]; it never touches the tables. A search matches an
//! exact phrase, the words and the meaning, and every query is limited to
//! one owner, which the caller derives from the agent's token and never
//! from arguments.
//!
//! All text here was written by people, agents or documents: it is
//! stored and returned as untrusted data (constitution VI).

pub mod check;
pub mod kinds;
pub mod models;
pub mod passages;
pub mod query;
pub mod worker;

use crate::model::Untrusted;
use query::{Lists, Matched};
use serde_json::Value;
use sesh_core::SearchSettings;
use sesh_core::util::Locked;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio_postgres::types::ToSql;

/// An item to index: one thing of a registered kind, of one person.
pub struct Put<'a> {
    pub owner: &'a str,
    pub kind: &'a str,
    /// The kind's own reference to the thing.
    pub r#ref: &'a str,
    pub title: &'a str,
    /// Short fields the kind gives; their text values are searchable.
    pub fields: Value,
    pub body: &'a str,
    /// Seconds from now; `None` takes the kind's default.
    pub ttl: Option<u64>,
}

/// What limits a search. The owner is not among them.
#[derive(Debug, Clone)]
pub struct Options<'a> {
    pub kind: Option<&'a str>,
    /// One item's reference, to search only that.
    pub item: Option<&'a str>,
    pub limit: usize,
    pub rerank: bool,
    /// The least similarity for a passage found by meaning.
    pub min_similarity: f64,
    /// Meaning matches further than this below the best are dropped.
    pub margin: Option<f64>,
    /// Leave out items whose short field of this name is `true`.
    pub without: Option<&'a str>,
}

/// A passage as stored, with its item's own details.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub kind: String,
    pub r#ref: String,
    pub title: String,
    pub fields: Value,
    pub seq: u32,
    pub starts: usize,
    pub ends: usize,
    pub text: String,
}

/// One result: a passage, where it is, and how it matched.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub kind: String,
    pub r#ref: String,
    pub title: Untrusted,
    pub passage: Untrusted,
    pub fields: Value,
    /// The passage's number in the item, and its characters in the body.
    pub part: u32,
    pub from: usize,
    pub to: usize,
    pub matched: Matched,
    /// How to read around the passage, when the kind has a way.
    pub read: Option<String>,
}

/// A search's answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub hits: Vec<Hit>,
    /// There were further results past the limit, of this person's only.
    pub more: bool,
    pub reranked: bool,
    /// The question was matched by meaning too.
    pub meaning: bool,
}

/// The two models a search may use (specs/027 research.md R4). Either
/// may be missing, down or slow: a search answers without it.
#[async_trait::async_trait]
pub trait Models: Sync {
    /// The question's vector.
    async fn embed_query(&self, text: &str) -> Option<Vec<f32>>;
    /// A score for each passage against the question, in the order given.
    async fn rerank(&self, query: &str, passages: &[String]) -> Option<Vec<f32>>;
}

/// No models: phrases and words only.
pub struct NoModels;

#[async_trait::async_trait]
impl Models for NoModels {
    async fn embed_query(&self, _: &str) -> Option<Vec<f32>> {
        None
    }
    async fn rerank(&self, _: &str, _: &[String]) -> Option<Vec<f32>> {
        None
    }
}

/// One line of the index's status: counts only.
#[derive(Debug, Clone, PartialEq)]
pub struct Count {
    pub owner: String,
    pub kind: String,
    pub items: u64,
    pub passages: u64,
    /// Passages with no vector from the current embedding model.
    pub waiting: u64,
    /// Items with a time to live.
    pub expiring: u64,
}

struct Stored {
    id: i64,
    seq: u32,
    starts: usize,
    ends: usize,
    text: String,
    embedding: Option<Vec<f32>>,
    embed_model: Option<String>,
}

struct Item {
    owner: String,
    kind: String,
    r#ref: String,
    title: String,
    fields: Value,
    expires_at: Option<u64>,
    passages: Vec<Stored>,
}

enum Store {
    Postgres {
        db: crate::db::Db,
    },
    /// Unit tests and the eval project.
    Memory {
        items: Mutex<Vec<Item>>,
        next: AtomicU64,
    },
}

pub struct Index {
    store: Store,
    /// Items pruned since start, and searches that skipped reranking.
    pub pruned: AtomicU64,
    pub rerank_skipped: AtomicU64,
    /// Woken when passages may be waiting for a vector.
    pub changed: tokio::sync::Notify,
}

const UNAVAILABLE: &str = "the index is unavailable";
const COLUMNS: &str =
    "p.id, i.kind, i.ref, i.title, i.fields::text, p.seq, p.starts, p.ends, p.text";
/// Every search's scope: the owner, unexpired, and the caller's limits.
/// `$1` owner, `$2` now, `$3` kind, `$4` item reference, `$5` the field
/// that leaves an item out.
const SCOPE: &str = "FROM index_passages p JOIN index_items i ON i.id = p.item \
    WHERE p.owner = $1 AND i.owner = $1 AND (i.expires_at IS NULL OR i.expires_at > $2) \
    AND ($3::text IS NULL OR p.kind = $3) AND ($4::text IS NULL OR i.ref = $4) \
    AND NOT coalesce(i.fields -> $5::text = 'true'::jsonb, false)";

/// A vector as a pgvector literal (`'[0.1,0.2]'::vector`).
pub fn literal(v: &[f32]) -> String {
    let parts: Vec<String> = v.iter().map(|x| format!("{x}")).collect();
    format!("[{}]", parts.join(","))
}

pub fn normalise(mut v: Vec<f32>) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
    v
}

pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// The searchable text of an item's short fields: its string values.
fn fields_text(fields: &Value) -> String {
    fields
        .as_object()
        .map(|o| {
            o.values()
                .flat_map(|v| match v {
                    Value::String(s) => vec![s.clone()],
                    Value::Array(a) => a
                        .iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect(),
                    _ => vec![],
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

fn row(r: &tokio_postgres::Row) -> (i64, Row) {
    (
        r.get(0),
        Row {
            kind: r.get(1),
            r#ref: r.get(2),
            title: r.get(3),
            fields: serde_json::from_str(r.get::<_, &str>(4)).unwrap_or(Value::Null),
            seq: r.get::<_, i32>(5) as u32,
            starts: r.get::<_, i32>(6) as usize,
            ends: r.get::<_, i32>(7) as usize,
            text: r.get(8),
        },
    )
}

impl Index {
    pub fn postgres(url: String) -> Self {
        Self::with(Store::Postgres {
            db: crate::db::Db::new(url),
        })
    }

    pub fn memory() -> Self {
        Self::with(Store::Memory {
            items: Mutex::default(),
            next: AtomicU64::new(1),
        })
    }

    fn with(store: Store) -> Self {
        Index {
            store,
            pruned: AtomicU64::new(0),
            rerank_skipped: AtomicU64::new(0),
            changed: tokio::sync::Notify::new(),
        }
    }

    async fn with_client<T>(
        db: &crate::db::Db,
        f: impl AsyncFnOnce(&tokio_postgres::Client) -> Result<T, tokio_postgres::Error>,
    ) -> Result<T, String> {
        let mut guard = db.lock().await.map_err(|_| UNAVAILABLE.to_string())?;
        let r = f(guard.as_ref().expect("client")).await;
        crate::db::Db::done(&mut guard, r).map_err(|e| {
            // The error's text may quote a statement, never a parameter.
            tracing::warn!("index: {}", e.code().map(|c| c.code()).unwrap_or("io"));
            UNAVAILABLE.to_string()
        })
    }

    /// Adds the item, or replaces it whole: its row and its passages
    /// together. The text is searchable when this returns; vectors follow.
    pub async fn put(&self, s: &SearchSettings, p: Put<'_>, now: u64) -> Result<(), String> {
        let kind = kinds::get(p.kind).ok_or_else(|| format!("{} isn't a kind", p.kind))?;
        if p.r#ref.is_empty() || p.r#ref.chars().count() > 200 {
            return Err("an item's reference is 1 to 200 characters".into());
        }
        let title: String = p.title.chars().take(500).collect();
        let (parts, cut) = passages::split(&title, &fields_text(&p.fields), p.body, s);
        let expires_at = p.ttl.or(kind.ttl).map(|t| now.saturating_add(t));
        self.changed.notify_one();
        match &self.store {
            Store::Memory { items, next } => {
                let mut all = items.locked();
                let old = all
                    .iter()
                    .position(|i| i.owner == p.owner && i.kind == p.kind && i.r#ref == p.r#ref)
                    .map(|at| all.remove(at));
                let same = old.as_ref().is_some_and(|o| {
                    o.passages.len() == parts.len()
                        && o.passages
                            .iter()
                            .zip(&parts)
                            .all(|(a, b)| a.seq == b.seq && a.text == b.text)
                });
                let passages = match old {
                    Some(o) if same => o.passages,
                    _ => parts
                        .into_iter()
                        .map(|x| Stored {
                            id: next.fetch_add(1, Ordering::Relaxed) as i64,
                            seq: x.seq,
                            starts: x.starts,
                            ends: x.ends,
                            text: x.text,
                            embedding: None,
                            embed_model: None,
                        })
                        .collect(),
                };
                all.push(Item {
                    owner: p.owner.into(),
                    kind: p.kind.into(),
                    r#ref: p.r#ref.into(),
                    title,
                    fields: p.fields,
                    expires_at,
                    passages,
                });
                let _ = cut;
                Ok(())
            }
            Store::Postgres { db } => {
                let fields = p.fields.to_string();
                let (expires, now) = (expires_at.map(|e| e as i64), now as i64);
                let seqs: Vec<i32> = parts.iter().map(|x| x.seq as i32).collect();
                let starts: Vec<i32> = parts.iter().map(|x| x.starts as i32).collect();
                let ends: Vec<i32> = parts.iter().map(|x| x.ends as i32).collect();
                let texts: Vec<&str> = parts.iter().map(|x| x.text.as_str()).collect();
                Self::with_client(db, async |c| {
                    c.batch_execute("BEGIN").await?;
                    let done = async {
                        let id: String = c
                            .query_one(
                                "INSERT INTO index_items (owner, kind, ref, title, fields, cut, expires_at, updated_at) \
                                 VALUES ($1, $2, $3, $4, $5::text::jsonb, $6, $7, $8) \
                                 ON CONFLICT (owner, kind, ref) DO UPDATE SET title = $4, fields = $5::text::jsonb, cut = $6, expires_at = $7, updated_at = $8 \
                                 RETURNING id::text",
                                &[&p.owner, &p.kind, &p.r#ref, &title, &fields, &cut, &expires, &now],
                            )
                            .await?
                            .get(0);
                        // Unchanged text keeps its passages, and so its vectors.
                        let old = c
                            .query(
                                "SELECT seq, text FROM index_passages WHERE item = $1::text::uuid ORDER BY seq",
                                &[&id],
                            )
                            .await?;
                        let same = old.len() == seqs.len()
                            && old.iter().zip(seqs.iter().zip(&texts)).all(|(r, (s, t))| {
                                r.get::<_, i32>(0) == *s && r.get::<_, &str>(1) == *t
                            });
                        if !same {
                            c.execute("DELETE FROM index_passages WHERE item = $1::text::uuid", &[&id])
                                .await?;
                            c.execute(
                                "INSERT INTO index_passages (item, owner, kind, seq, starts, ends, text) \
                                 SELECT $1::text::uuid, $2, $3, x.seq, x.starts, x.ends, x.text \
                                 FROM unnest($4::int[], $5::int[], $6::int[], $7::text[]) AS x(seq, starts, ends, text)",
                                &[&id, &p.owner, &p.kind, &seqs, &starts, &ends, &texts],
                            )
                            .await?;
                        }
                        Ok(())
                    }
                    .await;
                    match done {
                        Ok(()) => c.batch_execute("COMMIT").await,
                        Err(e) => {
                            let _ = c.batch_execute("ROLLBACK").await;
                            Err(e)
                        }
                    }
                })
                .await
            }
        }
    }

    /// Removes the item with its passages; whether there was one.
    pub async fn remove(&self, owner: &str, kind: &str, r#ref: &str) -> Result<bool, String> {
        match &self.store {
            Store::Memory { items, .. } => {
                let mut all = items.locked();
                let before = all.len();
                all.retain(|i| !(i.owner == owner && i.kind == kind && i.r#ref == r#ref));
                Ok(all.len() != before)
            }
            Store::Postgres { db } => {
                Self::with_client(db, async |c| {
                    c.execute(
                        "DELETE FROM index_items WHERE owner = $1 AND kind = $2 AND ref = $3",
                        &[&owner, &kind, &r#ref],
                    )
                    .await
                    .map(|n| n > 0)
                })
                .await
            }
        }
    }

    /// Removes everything of one person, or one kind of theirs; how many
    /// items.
    pub async fn remove_all(&self, owner: &str, kind: Option<&str>) -> Result<u64, String> {
        match &self.store {
            Store::Memory { items, .. } => {
                let mut all = items.locked();
                let before = all.len();
                all.retain(|i| !(i.owner == owner && kind.is_none_or(|k| i.kind == k)));
                Ok((before - all.len()) as u64)
            }
            Store::Postgres { db } => {
                Self::with_client(db, async |c| {
                    c.execute(
                    "DELETE FROM index_items WHERE owner = $1 AND ($2::text IS NULL OR kind = $2)",
                    &[&owner, &kind],
                )
                .await
                })
                .await
            }
        }
    }

    /// Deletes items whose time has passed; how many.
    pub async fn sweep(&self, now: u64) -> Result<u64, String> {
        let n = match &self.store {
            Store::Memory { items, .. } => {
                let mut all = items.locked();
                let before = all.len();
                all.retain(|i| i.expires_at.is_none_or(|e| e > now));
                (before - all.len()) as u64
            }
            Store::Postgres { db } => {
                let now = now as i64;
                Self::with_client(db, async |c| {
                    c.execute(
                        "DELETE FROM index_items WHERE expires_at IS NOT NULL AND expires_at <= $1",
                        &[&now],
                    )
                    .await
                })
                .await?
            }
        };
        self.pruned.fetch_add(n, Ordering::Relaxed);
        Ok(n)
    }

    /// The three candidate lists for one owner's question, and the rows
    /// they name.
    async fn candidates(
        &self,
        owner: &str,
        q: &query::Parsed,
        o: &Options<'_>,
        qvec: Option<&[f32]>,
        n: usize,
        now: u64,
    ) -> Result<(Lists, HashMap<i64, Row>), String> {
        match &self.store {
            Store::Memory { items, .. } => {
                let all = items.locked();
                let mut rows = HashMap::new();
                let (mut phrase, mut words, mut any, mut meaning) =
                    (vec![], vec![], vec![], vec![]);
                let phrases: Vec<Vec<String>> =
                    q.phrases.iter().map(|p| query::tokens(p)).collect();
                let (qw, qc) = (query::tokens(&q.words), query::content_words(&q.words));
                for i in all.iter().filter(|i| {
                    i.owner == owner
                        && i.expires_at.is_none_or(|e| e > now)
                        && o.kind.is_none_or(|k| i.kind == k)
                        && o.item.is_none_or(|r| i.r#ref == r)
                        && !o.without.is_some_and(|f| i.fields[f] == Value::Bool(true))
                }) {
                    for p in &i.passages {
                        let t = query::tokens(&p.text);
                        let count = |ws: &[String]| ws.iter().filter(|w| t.contains(w)).count();
                        if !phrases.is_empty() && phrases.iter().all(|ph| query::has_phrase(&t, ph))
                        {
                            phrase.push(p.id);
                        }
                        if !qw.is_empty() && count(&qw) == qw.len() {
                            words.push((t.iter().filter(|w| qw.contains(w)).count(), p.id));
                        } else if count(&qc) > 0 {
                            any.push((count(&qc), p.id));
                        }
                        if let (Some(a), Some(b)) = (qvec, &p.embedding) {
                            let sim = f64::from(cosine(a, b));
                            if sim >= o.min_similarity {
                                meaning.push((sim, p.id));
                            }
                        }
                        rows.insert(
                            p.id,
                            Row {
                                kind: i.kind.clone(),
                                r#ref: i.r#ref.clone(),
                                title: i.title.clone(),
                                fields: i.fields.clone(),
                                seq: p.seq,
                                starts: p.starts,
                                ends: p.ends,
                                text: p.text.clone(),
                            },
                        );
                    }
                }
                // Every word, else any word that means something.
                let mut by_words = if words.is_empty() { any } else { words };
                by_words.sort_by_key(|x| (std::cmp::Reverse(x.0), x.1));
                let mut meaning = query::near_best(meaning, o.margin);
                phrase.truncate(n);
                meaning.truncate(n);
                let lists = Lists {
                    phrase,
                    words: by_words.into_iter().take(n).map(|x| x.1).collect(),
                    meaning,
                };
                rows.retain(|id, _| {
                    lists.phrase.contains(id)
                        || lists.words.contains(id)
                        || lists.meaning.contains(id)
                });
                Ok((lists, rows))
            }
            Store::Postgres { db } => {
                let (now, n) = (now as i64, n as i64);
                let scope: [&(dyn ToSql + Sync); 5] = [&owner, &now, &o.kind, &o.item, &o.without];
                let lit = qvec.map(literal);
                let any = query::content_words(&q.words).join(" | ");
                Self::with_client(db, async |c| {
                    let mut rows = HashMap::new();
                    let mut lists = Lists::default();
                    if !q.phrases.is_empty() {
                        let mut params = scope.to_vec();
                        let mut sql = format!("SELECT {COLUMNS} {SCOPE}");
                        for p in &q.phrases {
                            params.push(p);
                            sql += &format!(" AND p.tsv @@ phraseto_tsquery('simple', ${})", params.len());
                        }
                        params.push(&n);
                        sql += &format!(
                            " ORDER BY ts_rank_cd(p.tsv, phraseto_tsquery('simple', $6)) DESC, p.id LIMIT ${}",
                            params.len()
                        );
                        for r in c.query(&sql, &params).await? {
                            let (id, x) = row(&r);
                            lists.phrase.push(id);
                            rows.insert(id, x);
                        }
                    }
                    if !q.words.is_empty() {
                        for (make, text) in [("plainto_tsquery", &q.words), ("to_tsquery", &any)] {
                            if text.is_empty() || !lists.words.is_empty() {
                                continue;
                            }
                            let mut params = scope.to_vec();
                            params.extend_from_slice(&[text, &n]);
                            let sql = format!(
                                "SELECT {COLUMNS} {SCOPE} AND p.tsv @@ {make}('simple', $6) \
                                 ORDER BY ts_rank_cd(p.tsv, {make}('simple', $6)) DESC, p.id LIMIT $7"
                            );
                            for r in c.query(&sql, &params).await? {
                                let (id, x) = row(&r);
                                lists.words.push(id);
                                rows.insert(id, x);
                            }
                        }
                    }
                    if let Some(l) = &lit {
                        // One person's passages may be a small part of the
                        // whole: keep scanning until the limit is met.
                        c.batch_execute("SET hnsw.iterative_scan = strict_order").await?;
                        let mut params = scope.to_vec();
                        params.extend_from_slice(&[l, &o.min_similarity, &n]);
                        let sql = format!(
                            "SELECT {COLUMNS}, 1 - (p.embedding <=> $6::text::vector) {SCOPE} \
                             AND p.embedding IS NOT NULL AND 1 - (p.embedding <=> $6::text::vector) >= $7 \
                             ORDER BY p.embedding <=> $6::text::vector LIMIT $8"
                        );
                        let mut scored = vec![];
                        for r in c.query(&sql, &params).await? {
                            let (id, x) = row(&r);
                            scored.push((r.get::<_, f64>(9), id));
                            rows.insert(id, x);
                        }
                        lists.meaning = query::near_best(scored, o.margin);
                    }
                    Ok((lists, rows))
                })
                .await
            }
        }
    }

    /// Searches one owner's things. `owner` comes from the caller's
    /// token; nothing in `query` or `o` can widen it.
    pub async fn search(
        &self,
        s: &SearchSettings,
        owner: &str,
        query: &str,
        o: &Options<'_>,
        models: &dyn Models,
        now: u64,
    ) -> Result<Found, String> {
        if o.kind.is_some_and(|k| kinds::get(k).is_none()) {
            return Err("no such kind".into());
        }
        let q = query::parse(query);
        let qvec = if q.words.is_empty() {
            None
        } else {
            models.embed_query(&q.words).await
        };
        let n = (s.candidates as usize).max(o.limit);
        let (lists, rows) = self
            .candidates(owner, &q, o, qvec.as_deref(), n, now)
            .await?;
        let mut fused = query::fuse(&lists);
        let mut reranked = false;
        if o.rerank && !fused.is_empty() {
            let head: Vec<String> = fused
                .iter()
                .take(s.candidates as usize)
                .map(|(id, _)| {
                    let r = &rows[id];
                    if r.title.is_empty() || r.seq == 0 {
                        r.text.clone()
                    } else {
                        format!("{}\n{}", r.title, r.text)
                    }
                })
                .collect();
            let budget = std::time::Duration::from_millis(s.rerank_ms);
            match tokio::time::timeout(budget, models.rerank(&q.words, &head)).await {
                Ok(Some(scores)) if scores.len() == head.len() => {
                    query::rerank(&mut fused, &scores);
                    reranked = true;
                }
                _ => {
                    self.rerank_skipped.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
        let more = fused.len() > o.limit;
        let hits = fused
            .into_iter()
            .take(o.limit)
            .map(|(id, matched)| {
                let r = &rows[&id];
                Hit {
                    kind: r.kind.clone(),
                    r#ref: r.r#ref.clone(),
                    title: Untrusted::of(r.title.clone()),
                    passage: Untrusted::of(r.text.clone()),
                    fields: r.fields.clone(),
                    part: r.seq,
                    from: r.starts,
                    to: r.ends,
                    matched,
                    read: kinds::get(&r.kind)
                        .and_then(|k| k.read)
                        .map(|f| f(&r.r#ref, r.starts)),
                }
            })
            .collect();
        Ok(Found {
            hits,
            more,
            reranked,
            meaning: qvec.is_some(),
        })
    }

    /// Passages with no vector from the embedding model `tag`, oldest
    /// first: their ids, owners and the text to embed (the title, then
    /// the text).
    pub async fn waiting(
        &self,
        tag: &str,
        limit: usize,
    ) -> Result<Vec<(i64, String, String)>, String> {
        let text = |title: &str, seq: u32, text: &str| {
            if title.is_empty() || seq == 0 {
                text.to_string()
            } else {
                format!("{title}\n{text}")
            }
        };
        match &self.store {
            Store::Memory { items, .. } => Ok(items
                .locked()
                .iter()
                .flat_map(|i| {
                    i.passages
                        .iter()
                        .filter(|p| p.embed_model.as_deref() != Some(tag))
                        .map(|p| (p.id, i.owner.clone(), text(&i.title, p.seq, &p.text)))
                })
                .take(limit)
                .collect()),
            Store::Postgres { db } => {
                let limit = limit as i64;
                Self::with_client(db, async |c| {
                    let rows = c
                        .query(
                            "SELECT p.id, i.title, p.seq, p.text, p.owner FROM index_passages p JOIN index_items i ON i.id = p.item \
                             WHERE p.embed_model IS DISTINCT FROM $1 ORDER BY p.id LIMIT $2",
                            &[&tag, &limit],
                        )
                        .await?;
                    Ok(rows
                        .iter()
                        .map(|r| {
                            let t = text(r.get(1), r.get::<_, i32>(2) as u32, r.get(3));
                            (r.get(0), r.get(4), t)
                        })
                        .collect())
                })
                .await
            }
        }
    }

    /// Records a passage's vector and the model it came from.
    pub async fn set_vector(&self, id: i64, v: &[f32], tag: &str) -> Result<(), String> {
        match &self.store {
            Store::Memory { items, .. } => {
                for i in items.locked().iter_mut() {
                    if let Some(p) = i.passages.iter_mut().find(|p| p.id == id) {
                        p.embedding = Some(v.to_vec());
                        p.embed_model = Some(tag.into());
                    }
                }
                Ok(())
            }
            Store::Postgres { db } => {
                let lit = literal(v);
                Self::with_client(db, async |c| {
                    c.execute(
                        "UPDATE index_passages SET embedding = $2::text::vector, embed_model = $3 WHERE id = $1",
                        &[&id, &lit, &tag],
                    )
                    .await
                    .map(|_| ())
                })
                .await
            }
        }
    }

    /// Records the vector of an item that is one passage (a fact).
    pub async fn set_vector_of(
        &self,
        owner: &str,
        kind: &str,
        r#ref: &str,
        v: &[f32],
        tag: &str,
    ) -> Result<(), String> {
        match &self.store {
            Store::Memory { items, .. } => {
                for i in items
                    .locked()
                    .iter_mut()
                    .filter(|i| i.owner == owner && i.kind == kind && i.r#ref == r#ref)
                {
                    for p in i.passages.iter_mut().filter(|p| p.seq == 1) {
                        p.embedding = Some(v.to_vec());
                        p.embed_model = Some(tag.into());
                    }
                }
                Ok(())
            }
            Store::Postgres { db } => {
                let lit = literal(v);
                Self::with_client(db, async |c| {
                    c.execute(
                        "UPDATE index_passages p SET embedding = $4::text::vector, embed_model = $5 \
                         FROM index_items i WHERE i.id = p.item AND i.owner = $1 AND i.kind = $2 AND i.ref = $3 AND p.seq = 1",
                        &[&owner, &kind, &r#ref, &lit, &tag],
                    )
                    .await
                    .map(|_| ())
                })
                .await
            }
        }
    }

    /// Marks passages to be embedded again (one owner's, or all); how
    /// many. Their old vectors serve until the new ones arrive.
    pub async fn rebuild(&self, owner: Option<&str>) -> Result<u64, String> {
        match &self.store {
            Store::Memory { items, .. } => {
                let mut n = 0;
                for i in items
                    .locked()
                    .iter_mut()
                    .filter(|i| owner.is_none_or(|o| i.owner == o))
                {
                    for p in &mut i.passages {
                        p.embed_model = None;
                        n += 1;
                    }
                }
                Ok(n)
            }
            Store::Postgres { db } => {
                Self::with_client(db, async |c| {
                    c.execute(
                        "UPDATE index_passages SET embed_model = NULL WHERE $1::text IS NULL OR owner = $1",
                        &[&owner],
                    )
                    .await
                })
                .await
            }
        }
    }

    /// Every item of one kind, of every owner: its owner, reference,
    /// short fields and whole text. For the kind's own feature, to bring
    /// the index back in step with what it holds (memory's facts).
    pub async fn bodies(&self, kind: &str) -> Result<Vec<(String, String, Value, String)>, String> {
        match &self.store {
            Store::Memory { items, .. } => Ok(items
                .locked()
                .iter()
                .filter(|i| i.kind == kind)
                .map(|i| {
                    let text: Vec<&str> = i.passages.iter().map(|p| p.text.as_str()).collect();
                    (i.owner.clone(), i.r#ref.clone(), i.fields.clone(), text.join("\n"))
                })
                .collect()),
            Store::Postgres { db } => {
                Self::with_client(db, async |c| {
                    let rows = c
                        .query(
                            "SELECT i.owner, i.ref, i.fields::text, coalesce(string_agg(p.text, E'\\n' ORDER BY p.seq), '') \
                             FROM index_items i LEFT JOIN index_passages p ON p.item = i.id \
                             WHERE i.kind = $1 GROUP BY i.id",
                            &[&kind],
                        )
                        .await?;
                    Ok(rows
                        .iter()
                        .map(|r| {
                            (
                                r.get(0),
                                r.get(1),
                                serde_json::from_str(r.get::<_, &str>(2)).unwrap_or(Value::Null),
                                r.get(3),
                            )
                        })
                        .collect())
                })
                .await
            }
        }
    }

    /// The size of the vector column in the database; none if there is
    /// no column yet (or no database: the in-memory index takes any size).
    pub async fn vector_size(&self) -> Result<Option<u32>, String> {
        match &self.store {
            Store::Memory { .. } => Ok(None),
            Store::Postgres { db } => {
                Self::with_client(db, async |c| {
                    let r = c
                        .query_opt(
                            "SELECT atttypmod FROM pg_attribute WHERE attrelid = 'index_passages'::regclass AND attname = 'embedding' AND NOT attisdropped",
                            &[],
                        )
                        .await?;
                    Ok(r.map(|r| r.get::<_, i32>(0) as u32))
                })
                .await
            }
        }
    }

    /// Counts by person and kind. No title, passage or reference.
    pub async fn status(&self, tag: &str) -> Result<Vec<Count>, String> {
        match &self.store {
            Store::Memory { items, .. } => {
                let mut out: Vec<Count> = vec![];
                for i in items.locked().iter() {
                    let at = match out
                        .iter()
                        .position(|c| c.owner == i.owner && c.kind == i.kind)
                    {
                        Some(at) => at,
                        None => {
                            out.push(Count {
                                owner: i.owner.clone(),
                                kind: i.kind.clone(),
                                items: 0,
                                passages: 0,
                                waiting: 0,
                                expiring: 0,
                            });
                            out.len() - 1
                        }
                    };
                    out[at].items += 1;
                    out[at].passages += i.passages.len() as u64;
                    out[at].waiting += i
                        .passages
                        .iter()
                        .filter(|p| p.embed_model.as_deref() != Some(tag))
                        .count() as u64;
                    out[at].expiring += u64::from(i.expires_at.is_some());
                }
                out.sort_by(|a, b| (&a.owner, &a.kind).cmp(&(&b.owner, &b.kind)));
                Ok(out)
            }
            Store::Postgres { db } => {
                Self::with_client(db, async |c| {
                    let rows = c
                        .query(
                            "SELECT i.owner, i.kind, count(DISTINCT i.id), count(p.id), \
                             count(p.id) FILTER (WHERE p.embed_model IS DISTINCT FROM $1), \
                             count(DISTINCT i.id) FILTER (WHERE i.expires_at IS NOT NULL) \
                             FROM index_items i LEFT JOIN index_passages p ON p.item = i.id \
                             GROUP BY i.owner, i.kind ORDER BY i.owner, i.kind",
                            &[&tag],
                        )
                        .await?;
                    Ok(rows
                        .iter()
                        .map(|r| Count {
                            owner: r.get(0),
                            kind: r.get(1),
                            items: r.get::<_, i64>(2) as u64,
                            passages: r.get::<_, i64>(3) as u64,
                            waiting: r.get::<_, i64>(4) as u64,
                            expiring: r.get::<_, i64>(5) as u64,
                        })
                        .collect())
                })
                .await
            }
        }
    }
}

/// Prunes expired items every `sweep_secs`.
pub async fn sweeper(gw: std::sync::Arc<crate::Gateway>) {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(
            gw.settings.search.sweep_secs,
        ))
        .await;
        let _ = gw.index.sweep(crate::approvals::now()).await;
    }
}

#[cfg(test)]
mod tests;
