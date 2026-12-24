//! The fixed question set (specs/027 research.md R9): a made-up car
//! manual, twenty facts and forty questions with the passage each should
//! find. The unit tests run it against stand-in models, so a change that
//! makes search worse fails; the operator runs it against the configured
//! models with `sesh library check <owner>`. No household data is in it.
//!
//! The check runs in the named person's index, under the library's own
//! kind ([`CHECK`]), which no agent's search reads. Its vectors are the
//! core's deferred work, never made in an action, so it takes two runs:
//! the first indexes the set; once its passages are embedded (or at once,
//! with no embedding model), the next asks every question, makes every
//! model call before it writes, then removes the set and answers with
//! numbers only.

use super::CHECK;
use serde_json::{Value, json};
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::Words;
use sesh_gateway_core::index::{Options, Put};

pub const MANUAL: &str = include_str!("fixture/manual.txt");
pub const FACTS: &str = include_str!("fixture/facts.txt");
const QUESTIONS: &str = include_str!("fixture/questions.tsv");

const INDEXED: Words = Words::new(
    "The question set is indexed for this person. Run the check again once its passages are \
embedded (`sesh library status` shows how many wait); with no embedding model, at once.",
);
const EMBEDDING: Words = Words::new(
    "The question set's passages still wait for their vectors. Run the check again shortly; if \
the number doesn't fall, see `sesh doctor`'s model-channel check.",
);

/// One sort of question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    /// An exact phrase in quotes: its passage must come first.
    Phrase,
    /// A code or a name, as written.
    Code,
    /// The same thing in other words.
    Words,
    /// Asked in another language than the text.
    Language,
}

pub struct Question {
    pub sort: Sort,
    pub ask: &'static str,
    /// Text only the expected passage holds.
    pub expect: &'static str,
}

pub fn questions() -> Vec<Question> {
    QUESTIONS
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let mut p = l.split('\t');
            let sort = match p.next() {
                Some("phrase") => Sort::Phrase,
                Some("code") => Sort::Code,
                Some("words") => Sort::Words,
                _ => Sort::Language,
            };
            Question {
                sort,
                ask: p.next().unwrap_or(""),
                expect: p.next().unwrap_or(""),
            }
        })
        .collect()
}

/// How a run went: counts and times, no text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub questions: usize,
    /// Questions whose passage was among the first three results.
    pub in_first_three: usize,
    /// (asked, found) per sort; a phrase is found only when first.
    pub phrase: (usize, usize),
    pub code: (usize, usize),
    pub words: (usize, usize),
    pub language: (usize, usize),
    pub mean_ms: u64,
    pub max_ms: u64,
    /// Whether every search matched by meaning, and was reranked.
    pub meaning: bool,
    pub reranked: bool,
}

impl Report {
    pub fn to_json(&self) -> Value {
        let pair = |p: (usize, usize)| json!({"asked": p.0, "found": p.1});
        json!({
            "state": "checked",
            "questions": self.questions,
            "in_first_three": self.in_first_three,
            "phrase": pair(self.phrase),
            "code": pair(self.code),
            "words": pair(self.words),
            "language": pair(self.language),
            "mean_ms": self.mean_ms,
            "max_ms": self.max_ms,
            "meaning": self.meaning,
            "reranked": self.reranked,
        })
    }
}

/// Indexes the set for this owner: the manual as one long item, each
/// fact as its own.
async fn index(cx: &Cx<'_>) -> Result<(), Refusal> {
    let put = |r: String, title: &'static str, body: &'static str| {
        let ix = &cx.index;
        async move {
            ix.put(Put {
                kind: CHECK,
                r#ref: &r,
                title,
                fields: json!({}),
                body,
                ttl: None,
            })
            .await
        }
    };
    put("manual".into(), "Car manual", MANUAL).await?;
    for (i, fact) in FACTS.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        put(format!("fact-{i}"), "", fact).await?;
    }
    Ok(())
}

/// Asks every question of this owner's indexed set.
pub async fn ask(cx: &Cx<'_>) -> Result<Report, Refusal> {
    let mut r = Report {
        meaning: true,
        reranked: true,
        ..Report::default()
    };
    let mut total = 0u128;
    let o = Options {
        kind: Some(CHECK),
        limit: 3,
        rerank: true,
        ..Options::default()
    };
    for q in questions() {
        let started = std::time::Instant::now();
        let found = cx.index.search(q.ask, &o).await?;
        let ms = started.elapsed().as_millis();
        total += ms;
        r.max_ms = r.max_ms.max(ms as u64);
        r.meaning &= found.meaning;
        // With nothing found there was nothing to rerank.
        r.reranked &= found.reranked || found.hits.is_empty();
        let at = found
            .hits
            .iter()
            .position(|h| h.passage.as_data().contains(q.expect));
        r.questions += 1;
        r.in_first_three += usize::from(at.is_some());
        let (slot, ok) = match q.sort {
            Sort::Phrase => (&mut r.phrase, at == Some(0)),
            Sort::Code => (&mut r.code, at.is_some()),
            Sort::Words => (&mut r.words, at.is_some()),
            Sort::Language => (&mut r.language, at.is_some()),
        };
        slot.0 += 1;
        slot.1 += usize::from(ok);
    }
    r.mean_ms = (total / r.questions.max(1) as u128) as u64;
    Ok(r)
}

/// One run of the operator's check, for `cx.owner`.
pub async fn run(cx: &Cx<'_>) -> Result<Value, Refusal> {
    let status = cx.index.status().await?;
    let mine = status.counts.iter().find(|c| c.kind == CHECK);
    match mine {
        None => {
            index(cx).await?;
            Ok(json!({"state": "indexed", "note": INDEXED.text()}))
        }
        Some(c) if c.waiting > 0 => Ok(json!({
            "state": "embedding", "waiting": c.waiting, "of": c.passages, "note": EMBEDDING.text(),
        })),
        Some(_) => {
            // Every model call first; then the set goes.
            let report = ask(cx).await;
            cx.index.remove_all(Some(CHECK)).await?;
            Ok(report?.to_json())
        }
    }
}
