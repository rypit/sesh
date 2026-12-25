//! The index (specs/027, ADR 0034; specs/037 T015, ADR 0043 d8): the
//! core's, because features declare into it. Everything a person has that
//! can be found is an item of a declared kind with its passages, one
//! owner a row, under the owner policy. A feature reaches it only through
//! `cx.index`, in its action's own transaction:
//!
//! - `put`, `remove` and `remove_all` take only the kinds the feature
//!   declares (`Feature::searchable`); `search` reads those, or every
//!   registered kind for a feature declared to (`Searches::Every`).
//! - The gateway parses a question itself ([`query::parse`]): quotes mark
//!   phrases, everything else is words, nothing is a query operator.
//! - An item is found by its words and phrases as soon as it is put. Its
//!   vectors are deferred work (the core's `embed`, one owner's passages
//!   a call), never made inside the action's transaction; a search goes
//!   without meaning, or without reranking, and says so, when a model is
//!   unset, down or slow.
//! - Nothing of a query, a title or a passage goes into the audit log, a
//!   log or a status: [`Kernel::index_status`] holds counts.
//!
//! All text here was written by people, agents or documents: it is stored
//! and returned as untrusted data (constitution VI).

pub mod passages;
pub mod query;

use super::cx::{Cx, Refusal};
use super::data::{self, Rows, Scope};
use super::declare::{Background, Deferred, Feature, Reaches, Searches, Words};
use super::deferred::Later;
use super::kernel::Kernel;
use super::seams::model::{Content, EMBED, EMBED_QUERY, RERANK, Reply, Untrusted};
use futures_util::future::BoxFuture;
pub use query::Matched;
use query::{Lists, Parsed};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// A kind of thing a feature puts in the index: code, never configuration
/// (constitution VI). Its id is unique across the registry.
#[derive(Clone, Copy, Debug)]
pub struct Kind {
    /// `memory`, `file`: lower-case letters and `-`.
    pub id: &'static str,
    /// Seconds an item stays indexed unless its `put` says otherwise;
    /// `None` never expires.
    pub ttl: Option<u64>,
    /// How an agent reads around a result, given the item's reference and
    /// the passage's first character; `None` when the passage is all.
    pub read: Option<fn(&str, usize) -> String>,
    /// A name a search may give for this kind and the others that share
    /// it (specs/120 FR-003): lower-case letters and `-`, no kind's id.
    pub group: Option<&'static str>,
    /// Where a hit is, in a few words, from its reference, title and
    /// short fields (specs/120 FR-002): never searched, only returned.
    pub about: Option<fn(&str, &str, &Value) -> Value>,
}

/// An item to index: one thing of a declared kind, of the handler's owner.
pub struct Put<'b> {
    pub kind: &'b str,
    /// The kind's own reference to the thing: 1 to 200 characters.
    pub r#ref: &'b str,
    pub title: &'b str,
    /// Short fields; their text values are searchable.
    pub fields: Value,
    pub body: &'b str,
    /// Seconds from now; `None` takes the kind's default.
    pub ttl: Option<u64>,
}

/// What limits a search. The owner is not among them.
#[derive(Debug, Clone, Default)]
pub struct Options<'b> {
    pub kind: Option<&'b str>,
    /// One item's reference, to search only that.
    pub item: Option<&'b str>,
    /// At most this many hits (1 to 20; 0 takes the setting).
    pub limit: usize,
    pub rerank: bool,
    /// Meaning matches further than this below the best are dropped.
    pub margin: Option<f64>,
    /// The least similarity a meaning match needs; none takes the setting.
    pub min_similarity: Option<f64>,
    /// Leave out items whose short field of this name is `true`.
    pub without: Option<&'b str>,
    /// Kinds it reads that this search leaves out (a feature's own
    /// working items, never an agent's to find).
    pub leave_out: &'b [&'b str],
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
    /// Where the hit is, when the kind says.
    pub about: Option<Value>,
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

/// One owner's index, as a feature's handle reports it: counts by kind,
/// and which models serve it.
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub counts: Vec<Count>,
    /// The embedding model, when passages are embedded at all.
    pub embed_model: Option<String>,
    /// Its vector size, likewise.
    pub dimensions: Option<u32>,
    /// Whether a reranking model serves.
    pub rerank: bool,
}

/// One line of the index's status: counts only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Count {
    pub owner: String,
    pub kind: String,
    pub items: i64,
    pub passages: i64,
    /// Passages with no vector from the current embedding model.
    pub waiting: i64,
    /// Items with a time to live.
    pub expiring: i64,
}

#[derive(Clone)]
struct Row {
    kind: String,
    r#ref: String,
    title: String,
    fields: Value,
    seq: u32,
    starts: usize,
    ends: usize,
    text: String,
}

const UNDECLARED: Words = Words::new("This feature declares no such kind of item.");
const BAD_REF: Words = Words::new("An item's reference is 1 to 200 characters.");

/// The core's own deferred work: embedding one owner's waiting passages.
/// Not a feature: no registry lists it, and its id is the core's.
pub(crate) static WORK: Feature = Feature {
    id: "core",
    about: &Words::new("The core's own work."),
    reaches: Reaches {
        purposes: &[&EMBED],
        ..Reaches::NONE
    },
    background: Background {
        deferred: &[Deferred {
            kind: "embed",
            at_most: 1,
            handler: embed,
        }],
        ..Background::NONE
    },
    ..Feature::NONE
};

/// The deferred item that stands for "this owner's passages wait".
const WAITING: &str = "passages";

/// A vector as a pgvector literal.
fn literal(v: &[f32]) -> String {
    let parts: Vec<String> = v.iter().map(|x| format!("{x}")).collect();
    format!("[{}]", parts.join(","))
}

fn normalise(mut v: Vec<f32>) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
    v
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

/// What is embedded of a passage: the title, then its text.
fn embed_text(title: &str, seq: u32, text: &str) -> String {
    if title.is_empty() || seq == 0 {
        text.to_string()
    } else {
        format!("{title}\n{text}")
    }
}

/// A feature's handle on the index, in its action's transaction.
pub struct Index<'a> {
    k: &'a Kernel,
    f: &'static Feature,
    rows: Rows<'a>,
    now: i64,
    added: Arc<AtomicBool>,
    /// For an agent's call, the features it may use: a search of every
    /// kind reads only theirs (threat model F28). `None` for anyone else.
    granted: Option<Vec<String>>,
}

const COLUMNS: &str =
    "p.id, i.kind, i.ref, i.title, i.fields::text AS fields, p.seq, p.starts, p.ends, p.text";
/// Every search's scope: the owner, unexpired, the kinds it may read and
/// the caller's limits. `$1` owner, `$2` now, `$3` kinds, `$4` item
/// reference, `$5` the field that leaves an item out.
const SCOPE: &str = "FROM index_passages p JOIN index_items i ON i.id = p.item \
    WHERE p.owner = $1 AND i.owner = $1 AND (i.expires_at IS NULL OR i.expires_at > $2) \
    AND p.kind = ANY($3) AND ($4::text IS NULL OR i.ref = $4) \
    AND NOT coalesce(i.fields -> $5::text = 'true'::jsonb, false)";

fn row(r: &data::Row) -> Result<(i64, Row), data::Error> {
    let fields: String = data::col(r, "fields")?;
    Ok((
        data::col(r, "id")?,
        Row {
            kind: data::col(r, "kind")?,
            r#ref: data::col(r, "ref")?,
            title: data::col(r, "title")?,
            fields: serde_json::from_str(&fields).unwrap_or(Value::Null),
            seq: data::col::<i32>(r, "seq")? as u32,
            starts: data::col::<i32>(r, "starts")? as usize,
            ends: data::col::<i32>(r, "ends")? as usize,
            text: data::col(r, "text")?,
        },
    ))
}

impl<'a> Index<'a> {
    pub(crate) fn new(
        k: &'a Kernel,
        f: &'static Feature,
        rows: Rows<'a>,
        now: i64,
        added: Arc<AtomicBool>,
        granted: Option<Vec<String>>,
    ) -> Self {
        Index {
            k,
            f,
            rows,
            now,
            added,
            granted,
        }
    }

    fn own(&self, kind: &str) -> Result<&'static Kind, Refusal> {
        self.f
            .keeps
            .searchable
            .iter()
            .find(|k| k.id == kind)
            .ok_or(Refusal::Invalid(UNDECLARED))
    }

    /// The kinds this feature's search reads: its own, or every
    /// registered feature's, of those the calling agent may use.
    fn readable(&self) -> Vec<&'static Kind> {
        match self.f.keeps.searches {
            Searches::Own => self.f.keeps.searchable.iter().collect(),
            Searches::Every => self
                .k
                .registry
                .iter()
                .filter(|f| {
                    f.id == self.f.id
                        || self
                            .granted
                            .as_ref()
                            .is_none_or(|g| g.iter().any(|x| x == f.id))
                })
                .flat_map(|f| f.keeps.searchable.iter())
                .collect(),
        }
    }

    fn owner(&self) -> Result<&str, Refusal> {
        self.rows.owner().ok_or(Refusal::NotFound)
    }

    /// Adds the item, or replaces it whole. Its text is searchable when
    /// the action commits; its vectors are deferred work.
    pub async fn put(&self, p: Put<'_>) -> Result<(), Refusal> {
        let kind = self.own(p.kind)?;
        if p.r#ref.is_empty() || p.r#ref.chars().count() > 200 {
            return Err(Refusal::Invalid(BAD_REF));
        }
        let owner = self.owner()?.to_string();
        let s = &self.k.settings.search;
        let title: String = p.title.chars().take(500).collect();
        let (parts, cut) = passages::split(&title, &fields_text(&p.fields), p.body, s);
        let expires = p
            .ttl
            .or(kind.ttl)
            .map(|t| self.now.saturating_add(t as i64));
        let fields = p.fields.to_string();
        let id: i64 = self
            .rows
            .query_one(
                "INSERT INTO index_items (owner, kind, ref, title, fields, cut, expires_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5::text::jsonb, $6, $7, $8) \
                 ON CONFLICT (owner, kind, ref) DO UPDATE SET title = $4, fields = $5::text::jsonb, \
                 cut = $6, expires_at = $7, updated_at = $8 RETURNING id",
                &[&owner, &p.kind, &p.r#ref, &title, &fields, &cut, &expires, &self.now],
            )
            .await?
            .get("id");
        // Unchanged text keeps its passages, and so its vectors.
        let old = self
            .rows
            .query(
                "SELECT seq, text FROM index_passages WHERE item = $1 ORDER BY seq",
                &[&id],
            )
            .await?;
        let same = old.len() == parts.len()
            && old.iter().zip(&parts).all(|(r, x)| {
                r.get::<_, i32>("seq") as u32 == x.seq && r.get::<_, String>("text") == x.text
            });
        if same {
            return Ok(());
        }
        self.rows
            .execute("DELETE FROM index_passages WHERE item = $1", &[&id])
            .await?;
        let seqs: Vec<i32> = parts.iter().map(|x| x.seq as i32).collect();
        let starts: Vec<i32> = parts.iter().map(|x| x.starts as i32).collect();
        let ends: Vec<i32> = parts.iter().map(|x| x.ends as i32).collect();
        let texts: Vec<&str> = parts.iter().map(|x| x.text.as_str()).collect();
        self.rows
            .execute(
                "INSERT INTO index_passages (item, owner, kind, seq, starts, ends, text) \
                 SELECT $1, $2, $3, x.seq, x.starts, x.ends, x.text \
                 FROM unnest($4::int[], $5::int[], $6::int[], $7::text[]) AS x(seq, starts, ends, text)",
                &[&id, &owner, &p.kind, &seqs, &starts, &ends, &texts],
            )
            .await?;
        Later::new(self.rows, &WORK, self.now, self.added.clone())
            .add("embed", WAITING)
            .await
    }

    /// Removes the item with its passages; whether there was one.
    pub async fn remove(&self, kind: &str, r#ref: &str) -> Result<bool, Refusal> {
        self.own(kind)?;
        let n = self
            .rows
            .execute(
                "DELETE FROM index_items WHERE kind = $1 AND ref = $2",
                &[&kind, &r#ref],
            )
            .await?;
        Ok(n > 0)
    }

    /// Removes every item of one of its kinds, or of all of them; how many.
    pub async fn remove_all(&self, kind: Option<&str>) -> Result<u64, Refusal> {
        let kinds: Vec<&str> = match kind {
            Some(k) => vec![self.own(k)?.id],
            None => self.f.keeps.searchable.iter().map(|k| k.id).collect(),
        };
        Ok(self
            .rows
            .execute("DELETE FROM index_items WHERE kind = ANY($1)", &[&kinds])
            .await?)
    }

    /// This owner's items of one of its kinds: each one's reference and
    /// when it was last put, to bring the index in step with what the
    /// feature holds.
    pub async fn held(&self, kind: &str) -> Result<Vec<(String, i64)>, Refusal> {
        self.own(kind)?;
        let rows = self
            .rows
            .query(
                "SELECT ref, updated_at FROM index_items WHERE kind = $1 ORDER BY ref",
                &[&kind],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| (r.get::<_, String>("ref"), r.get::<_, i64>("updated_at")))
            .collect())
    }

    /// This owner's references of one of its kinds that start with
    /// `prefix` (a directory's items, say), by reference.
    pub async fn held_under(&self, kind: &str, prefix: &str) -> Result<Vec<String>, Refusal> {
        self.own(kind)?;
        let rows = self
            .rows
            .query(
                "SELECT ref FROM index_items WHERE kind = $1 AND starts_with(ref, $2) ORDER BY ref",
                &[&kind, &prefix],
            )
            .await?;
        Ok(rows.iter().map(|r| r.get::<_, String>("ref")).collect())
    }

    /// The short fields of this owner's item of one of its kinds, as it
    /// was last put; none if it holds no such item.
    pub async fn fields(&self, kind: &str, r#ref: &str) -> Result<Option<Value>, Refusal> {
        self.own(kind)?;
        let r = self
            .rows
            .query_opt(
                "SELECT fields::text AS fields FROM index_items WHERE kind = $1 AND ref = $2",
                &[&kind, &r#ref],
            )
            .await?;
        Ok(r.and_then(|r| serde_json::from_str(&r.get::<_, String>("fields")).ok()))
    }

    /// This owner's index, of the kinds this feature reads: counts by
    /// kind, and which models serve it (L-OPS-009). No title, passage or
    /// reference.
    pub async fn status(&self) -> Result<Status, Refusal> {
        let kinds: Vec<&str> = self.readable().iter().map(|k| k.id).collect();
        let s = &self.k.settings.search;
        let embeds = self.k.embeds();
        let tag = s.embed_tag().filter(|_| embeds).unwrap_or_default();
        let rows = self
            .rows
            .query(
                "SELECT i.kind, count(DISTINCT i.id) AS items, count(p.id) AS passages, \
                 count(p.id) FILTER (WHERE p.embed_model IS DISTINCT FROM $1 OR p.stale) AS waiting, \
                 count(DISTINCT i.id) FILTER (WHERE i.expires_at IS NOT NULL) AS expiring \
                 FROM index_items i LEFT JOIN index_passages p ON p.item = i.id \
                 WHERE i.kind = ANY($2) GROUP BY i.kind ORDER BY i.kind",
                &[&tag, &kinds],
            )
            .await?;
        let owner = self.owner()?.to_string();
        let counts = rows
            .iter()
            .map(|r| {
                Ok(Count {
                    owner: owner.clone(),
                    kind: data::col(r, "kind")?,
                    items: data::col(r, "items")?,
                    passages: data::col(r, "passages")?,
                    // With no embedding model nothing waits: nothing will
                    // be embedded.
                    waiting: if embeds { data::col(r, "waiting")? } else { 0 },
                    expiring: data::col(r, "expiring")?,
                })
            })
            .collect::<Result<Vec<_>, data::Error>>()?;
        Ok(Status {
            counts,
            embed_model: embeds.then(|| s.embed_model.clone()),
            dimensions: s.dimensions.filter(|_| embeds),
            rerank: self.k.seams.model.serves(RERANK.alias),
        })
    }

    /// Marks this owner's passages of the kinds this feature reads to be
    /// embedded again; how many. Their old vectors serve until the new
    /// ones arrive.
    pub async fn rebuild(&self) -> Result<u64, Refusal> {
        let kinds: Vec<&str> = self.readable().iter().map(|k| k.id).collect();
        let n = self
            .rows
            .execute(
                "UPDATE index_passages SET stale = true WHERE kind = ANY($1)",
                &[&kinds],
            )
            .await?;
        if n > 0 {
            Later::new(self.rows, &WORK, self.now, self.added.clone())
                .add("embed", WAITING)
                .await?;
        }
        Ok(n)
    }

    /// Searches this owner's items of the kinds this feature reads.
    pub async fn search(&self, question: &str, o: &Options<'_>) -> Result<Found, Refusal> {
        let readable = self.readable();
        let open: Vec<&'static Kind> = readable
            .iter()
            .copied()
            .filter(|k| !o.leave_out.contains(&k.id))
            .collect();
        // A name is a kind's id, or a group's, which reads every kind in
        // it (specs/120 FR-003).
        let kinds: Vec<&str> = match o.kind {
            Some(name) => open
                .iter()
                .filter(|k| k.id == name || k.group == Some(name))
                .map(|k| k.id)
                .collect(),
            None => open.iter().map(|k| k.id).collect(),
        };
        if o.kind.is_some() && kinds.is_empty() {
            return Err(Refusal::Invalid(UNDECLARED));
        }
        let owner = self.owner()?.to_string();
        let s = &self.k.settings.search;
        let limit = if o.limit == 0 {
            s.results as usize
        } else {
            o.limit.clamp(1, sesh_core::SEARCH_RESULTS_MAX as usize)
        };
        let q = query::parse(question);
        if !q.words.is_empty() {
            super::cx::not_holding(&self.rows, "a search by meaning");
        }
        let qvec = if q.words.is_empty() {
            None
        } else {
            self.k.embed_query(&owner, &q.words).await
        };
        let n = (s.candidates as usize).max(limit) as i64;
        let (lists, rows) = self
            .candidates(&owner, &kinds, &q, o, qvec.as_deref(), n)
            .await?;
        let mut fused = query::fuse(&lists);
        let mut reranked = false;
        if o.rerank && !fused.is_empty() {
            let head: Vec<String> = fused
                .iter()
                .take(s.candidates as usize)
                .map(|(id, _)| {
                    let r = &rows[id];
                    embed_text(&r.title, r.seq, &r.text)
                })
                .collect();
            let budget = std::time::Duration::from_millis(s.rerank_ms);
            if let Ok(Some(scores)) =
                tokio::time::timeout(budget, self.k.rerank(&owner, &q.words, &head)).await
                && scores.len() == head.len()
            {
                query::rerank(&mut fused, &scores);
                reranked = true;
            }
        }
        let more = fused.len() > limit;
        let hits = fused
            .into_iter()
            .take(limit)
            .map(|(id, matched)| {
                let r = &rows[&id];
                let kind = readable.iter().find(|k| k.id == r.kind);
                let read = kind.and_then(|k| k.read).map(|f| f(&r.r#ref, r.starts));
                let about = kind
                    .and_then(|k| k.about)
                    .map(|f| f(&r.r#ref, &r.title, &r.fields));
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
                    read,
                    about,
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

    /// The three candidate lists for one owner's question, and the rows
    /// they name.
    async fn candidates(
        &self,
        owner: &str,
        kinds: &[&str],
        q: &Parsed,
        o: &Options<'_>,
        qvec: Option<&[f32]>,
        n: i64,
    ) -> Result<(Lists, HashMap<i64, Row>), Refusal> {
        let kinds: Vec<String> = kinds.iter().map(|k| k.to_string()).collect();
        let scope: [&(dyn data::ToSql + Sync); 5] =
            [&owner, &self.now, &kinds, &o.item, &o.without];
        let mut rows = HashMap::new();
        let mut lists = Lists::default();
        if !q.phrases.is_empty() {
            let mut params = scope.to_vec();
            let mut sql = format!("SELECT {COLUMNS} {SCOPE}");
            for p in &q.phrases {
                params.push(p);
                sql += &format!(
                    " AND p.tsv @@ phraseto_tsquery('simple', ${})",
                    params.len()
                );
            }
            params.push(&n);
            sql += &format!(
                " ORDER BY ts_rank_cd(p.tsv, phraseto_tsquery('simple', $6)) DESC, p.id LIMIT ${}",
                params.len()
            );
            for r in self.rows.query(&sql, &params).await? {
                let (id, x) = row(&r)?;
                lists.phrase.push(id);
                rows.insert(id, x);
            }
        }
        if !q.words.is_empty() {
            let any = query::content_words(&q.words).join(" | ");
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
                for r in self.rows.query(&sql, &params).await? {
                    let (id, x) = row(&r)?;
                    lists.words.push(id);
                    rows.insert(id, x);
                }
            }
        }
        if let (Some(v), Some(tag)) = (qvec, self.k.settings.search.embed_tag()) {
            // Only vectors of the model in use are compared.
            let lit = literal(v);
            let min = o
                .min_similarity
                .unwrap_or(self.k.settings.search.min_similarity);
            let mut params = scope.to_vec();
            params.extend_from_slice(&[&lit, &min, &n, &tag]);
            let sql = format!(
                "SELECT {COLUMNS}, 1 - (p.embedding <=> $6::text::vector) AS sim {SCOPE} \
                 AND p.embedding IS NOT NULL AND p.embed_model = $9 \
                 AND 1 - (p.embedding <=> $6::text::vector) >= $7 \
                 ORDER BY p.embedding <=> $6::text::vector LIMIT $8"
            );
            let mut scored = vec![];
            for r in self.rows.query(&sql, &params).await? {
                let (id, x) = row(&r)?;
                scored.push((r.get::<_, f64>("sim"), id));
                rows.insert(id, x);
            }
            lists.meaning = query::near_best(scored, o.margin);
        }
        Ok((lists, rows))
    }
}

impl Kernel {
    /// Whether passages can be embedded at all: a size is set and the
    /// router serves the alias.
    fn embeds(&self) -> bool {
        self.settings.search.dimensions.is_some() && self.seams.model.serves(EMBED.alias)
    }

    /// Vectors for `texts`, each with `prefix`, normalised; none unless
    /// every one has the configured size.
    async fn vectors(
        &self,
        purpose: &'static super::seams::model::Purpose,
        owner: &str,
        prefix: &str,
        texts: &[String],
    ) -> Option<Vec<Vec<f32>>> {
        let size = self.settings.search.dimensions? as usize;
        if !self.seams.model.serves(purpose.alias) || texts.is_empty() {
            return None;
        }
        let sent: Vec<String> = texts.iter().map(|t| format!("{prefix}{t}")).collect();
        match self.model_call(purpose, owner, Content::Texts(&sent)).await {
            Ok(Reply::Vectors(v))
                if v.len() == texts.len() && v.iter().all(|x| x.len() == size) =>
            {
                Some(v.into_iter().map(normalise).collect())
            }
            _ => None,
        }
    }

    /// A question's vector, while someone waits; none without a model.
    async fn embed_query(&self, owner: &str, words: &str) -> Option<Vec<f32>> {
        let prefix = self.settings.search.query_prefix.clone();
        self.vectors(&EMBED_QUERY, owner, &prefix, &[words.to_string()])
            .await?
            .pop()
    }

    /// A score for each passage, in the order given.
    async fn rerank(&self, owner: &str, query: &str, passages: &[String]) -> Option<Vec<f32>> {
        if !self.seams.model.serves(RERANK.alias) {
            return None;
        }
        let content = Content::Rank { query, passages };
        match self.model_call(&RERANK, owner, content).await {
            Ok(Reply::Scores(s)) if s.len() == passages.len() => {
                Some(s.into_iter().map(|x| x as f32).collect())
            }
            _ => None,
        }
    }

    /// The index's housekeeping, a supervised job: deletes items whose
    /// time has passed, and, when passages can be embedded, adds the
    /// embedding work for every owner whose passages wait (after a start,
    /// a model that came back or a rebuild). How many items it deleted.
    pub async fn index_tick(&self) -> Result<u64, data::Error> {
        let mut conn = self.pool.sweep().await?;
        let tx = conn.begin(Scope::all_owners()).await?;
        let n = tx
            .rows()
            .execute(
                "DELETE FROM index_items WHERE expires_at IS NOT NULL AND expires_at <= $1",
                &[&self.now()],
            )
            .await?;
        if let Some(tag) = self.settings.search.embed_tag().filter(|_| self.embeds()) {
            let added = tx
                .rows()
                .execute(
                    "INSERT INTO deferred (owner, feature, kind, item, added_at, next_at, state) \
                     SELECT o.owner, 'core', 'embed', $2::text, $1::bigint, $1::bigint, 'waiting' \
                     FROM (SELECT DISTINCT owner FROM index_passages \
                     WHERE embed_model IS DISTINCT FROM $3 OR stale) o \
                     ON CONFLICT (owner, feature, kind, item) DO NOTHING",
                    &[&self.now(), &WAITING, &tag],
                )
                .await?;
            if added > 0 {
                tx.commit().await?;
                self.deferred_added.notify_one();
                return Ok(n);
            }
        }
        tx.commit().await?;
        Ok(n)
    }

    /// Marks passages to be embedded again (one owner's, or all); how
    /// many. Their old vectors serve until the new ones arrive.
    pub async fn index_rebuild(&self, owner: Option<&str>) -> Result<u64, data::Error> {
        let mut conn = self.pool.sweep().await?;
        let tx = conn.begin(Scope::all_owners()).await?;
        let n = tx
            .rows()
            .execute(
                "UPDATE index_passages SET stale = true WHERE $1::text IS NULL OR owner = $1",
                &[&owner],
            )
            .await?;
        tx.commit().await?;
        Ok(n)
    }

    /// Counts by person and kind (L-CNT-012). No title, passage or
    /// reference.
    pub async fn index_status(&self) -> Result<Vec<Count>, data::Error> {
        let tag = self.settings.search.embed_tag().unwrap_or_default();
        let mut conn = self.pool.sweep().await?;
        let tx = conn.begin(Scope::all_owners()).await?;
        let rows = tx
            .rows()
            .query(
                "SELECT i.owner, i.kind, count(DISTINCT i.id) AS items, count(p.id) AS passages, \
                 count(p.id) FILTER (WHERE p.embed_model IS DISTINCT FROM $1 OR p.stale) AS waiting, \
                 count(DISTINCT i.id) FILTER (WHERE i.expires_at IS NOT NULL) AS expiring \
                 FROM index_items i LEFT JOIN index_passages p ON p.item = i.id \
                 GROUP BY i.owner, i.kind ORDER BY i.owner, i.kind",
                &[&tag],
            )
            .await?;
        rows.iter()
            .map(|r| {
                Ok(Count {
                    owner: data::col(r, "owner")?,
                    kind: data::col(r, "kind")?,
                    items: data::col(r, "items")?,
                    passages: data::col(r, "passages")?,
                    waiting: data::col(r, "waiting")?,
                    expiring: data::col(r, "expiring")?,
                })
            })
            .collect()
    }
}

/// Passages read in one run of the embedding work, and texts per call.
const ROUND: i64 = 256;
const BATCH: usize = 16;

/// The core's deferred work: embeds one owner's waiting passages, one
/// owner per model call (L-ISO-069). Every call is made before anything
/// is written; a model that isn't configured leaves them waiting, and one
/// that fails is tried again later.
fn embed<'a>(cx: &'a mut Cx<'_>, _: String) -> BoxFuture<'a, Result<(), Refusal>> {
    Box::pin(async move {
        let k = cx.index.k;
        let Some(tag) = k.settings.search.embed_tag().filter(|_| k.embeds()) else {
            return Ok(());
        };
        let rows = cx
            .rows
            .query(
                "SELECT p.id, i.title, p.seq, p.text FROM index_passages p \
                 JOIN index_items i ON i.id = p.item \
                 WHERE p.embed_model IS DISTINCT FROM $1 OR p.stale ORDER BY p.id LIMIT $2",
                &[&tag, &ROUND],
            )
            .await?;
        let waiting: Vec<(i64, String)> = rows
            .iter()
            .map(|r| {
                (
                    r.get::<_, i64>("id"),
                    embed_text(
                        &r.get::<_, String>("title"),
                        r.get::<_, i32>("seq") as u32,
                        &r.get::<_, String>("text"),
                    ),
                )
            })
            .collect();
        let prefix = k.settings.search.passage_prefix.clone();
        let mut done = vec![];
        for batch in waiting.chunks(BATCH) {
            let texts: Vec<String> = batch.iter().map(|w| w.1.clone()).collect();
            let Some(v) = k.vectors(&EMBED, cx.owner.as_str(), &prefix, &texts).await else {
                return Err(Refusal::Unavailable(Words::new(
                    "The embedding model didn't answer.",
                )));
            };
            done.extend(batch.iter().map(|w| w.0).zip(v));
        }
        for (id, v) in done {
            cx.rows
                .execute(
                    "UPDATE index_passages SET embedding = $2::text::vector, embed_model = $3, \
                     stale = false WHERE id = $1",
                    &[&id, &literal(&v), &tag],
                )
                .await?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests;
