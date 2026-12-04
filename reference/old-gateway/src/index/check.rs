//! The fixed question set (specs/027 research.md R9): a made-up car
//! manual, twenty facts and forty questions with the passage each should
//! find. It runs in the unit tests against stand-in models, so a change
//! that makes search worse fails, and against the configured models when
//! the operator runs `sesh search check`. No household data is in it.

use super::{Index, Models, Options, Put, kinds};
use sesh_core::SearchSettings;

const MANUAL: &str = include_str!("fixture/manual.txt");
const FACTS: &str = include_str!("fixture/facts.txt");
const QUESTIONS: &str = include_str!("fixture/questions.tsv");

/// The scratch owner the check indexes its fixture for; the check
/// removes everything of it afterwards.
pub const OWNER: &str = "sesh-search-check";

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
    pub fn to_json(&self) -> serde_json::Value {
        let pair = |p: (usize, usize)| serde_json::json!({"asked": p.0, "found": p.1});
        serde_json::json!({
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

/// Indexes the fixture for `owner`: the manual as one long item, each
/// fact as its own.
pub async fn index_fixture(
    ix: &Index,
    s: &SearchSettings,
    owner: &str,
    now: u64,
) -> Result<(), String> {
    let put = |r: String, title: &'static str, body: &'static str| async move {
        let p = Put {
            owner,
            kind: kinds::CHECK.name,
            r#ref: &r,
            title,
            fields: serde_json::json!({}),
            body,
            ttl: None,
        };
        ix.put(s, p, now).await
    };
    put("manual".into(), "Car manual", MANUAL).await?;
    for (i, fact) in FACTS.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        put(format!("fact-{i}"), "", fact).await?;
    }
    Ok(())
}

/// Asks every question of `owner`'s indexed fixture.
pub async fn ask(
    ix: &Index,
    s: &SearchSettings,
    owner: &str,
    models: &dyn Models,
    now: u64,
) -> Result<Report, String> {
    let mut r = Report {
        meaning: true,
        reranked: true,
        ..Report::default()
    };
    let mut total = 0u128;
    let o = Options {
        kind: Some(kinds::CHECK.name),
        item: None,
        limit: 3,
        rerank: true,
        min_similarity: s.min_similarity,
        margin: None,
        without: None,
    };
    for q in questions() {
        let started = std::time::Instant::now();
        let found = ix.search(s, owner, q.ask, &o, models, now).await?;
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

/// The operator's check: the fixture indexed for the scratch owner,
/// embedded by the configured model, asked, and removed again whatever
/// happened.
pub async fn run(gw: &crate::Gateway) -> Result<Report, String> {
    let s = &gw.settings.search;
    let now = crate::approvals::now();
    let work = async {
        index_fixture(&gw.index, s, OWNER, now).await?;
        // Embed what the fixture added, while this request waits.
        if let Some(tag) = s.embed_tag().filter(|_| super::models::embeds(gw)) {
            for _ in 0..50 {
                let waiting = gw.index.status(&tag).await?;
                if !waiting.iter().any(|c| c.owner == OWNER && c.waiting > 0) {
                    break;
                }
                super::worker::round(gw).await?;
            }
        }
        let models = super::models::of(gw, OWNER);
        ask(&gw.index, s, OWNER, &models, now).await
    };
    let out = work.await;
    let _ = gw.index.remove_all(OWNER, None).await;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::NoModels;

    /// The stub model server's stand-in embeddings: each word hashed into
    /// one of 384 dimensions.
    fn hashed(text: &str) -> Vec<f32> {
        let mut v = vec![0.0f32; 384];
        for w in crate::index::query::tokens(text)
            .iter()
            .filter(|w| w.len() > 1)
        {
            let mut h: u64 = 0xcbf29ce484222325;
            for b in w.bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
            v[(h % 384) as usize] += 1.0;
        }
        crate::index::normalise(v)
    }

    struct Hashed;

    #[async_trait::async_trait]
    impl Models for Hashed {
        async fn embed_query(&self, text: &str) -> Option<Vec<f32>> {
            Some(hashed(text))
        }
        async fn rerank(&self, query: &str, passages: &[String]) -> Option<Vec<f32>> {
            let q = hashed(query);
            Some(
                passages
                    .iter()
                    .map(|p| crate::index::cosine(&q, &hashed(p)))
                    .collect(),
            )
        }
    }

    #[test]
    fn the_set_is_forty_questions_each_with_its_one_passage() {
        let q = questions();
        assert_eq!(q.len(), 40);
        let count = |s| q.iter().filter(|x| x.sort == s).count();
        assert_eq!(
            (
                count(Sort::Phrase),
                count(Sort::Code),
                count(Sort::Words),
                count(Sort::Language)
            ),
            (10, 10, 15, 5)
        );
        for x in &q {
            assert!(
                MANUAL.contains(x.expect) || FACTS.contains(x.expect),
                "{}",
                x.expect
            );
            assert!(!x.ask.is_empty());
        }
        assert_eq!(FACTS.lines().count(), 20);
    }

    #[tokio::test]
    async fn phrases_and_codes_are_found_with_no_model_at_all() {
        let ix = Index::memory();
        let s = SearchSettings::default();
        index_fixture(&ix, &s, "t", 1000).await.unwrap();
        let r = ask(&ix, &s, "t", &NoModels, 1000).await.unwrap();
        assert_eq!(
            r.phrase,
            (10, 10),
            "SC-002: an exact phrase finds its passage first"
        );
        assert_eq!(r.code, (10, 10), "codes and names match as written");
        assert!(!r.meaning && !r.reranked);
        // The manual is several passages, each findable by itself.
        let c = ix.status("t").await.unwrap();
        assert!(c[0].passages > 24, "{c:?}");
    }

    #[tokio::test]
    async fn with_stand_in_models_search_stays_above_its_floor() {
        let ix = Index::memory();
        let s = SearchSettings {
            // Hashed words score unrelated text near 0.
            min_similarity: 0.2,
            ..SearchSettings::default()
        };
        index_fixture(&ix, &s, "t", 1000).await.unwrap();
        for (id, _, text) in ix.waiting("hashed/384", 1000).await.unwrap() {
            ix.set_vector(id, &hashed(&text), "hashed/384")
                .await
                .unwrap();
        }
        let r = ask(&ix, &s, "t", &Hashed, 1000).await.unwrap();
        assert!(r.meaning && r.reranked);
        // The reranker never moves a phrase's passage off the top.
        assert_eq!(r.phrase, (10, 10), "{r:?}");
        assert_eq!(r.code, (10, 10), "{r:?}");
        // Stand-in vectors know only shared words: a floor, not SC-001.
        assert!(r.words.1 >= 11, "{r:?}");
        assert!(r.in_first_three >= 31, "{r:?}");
        let j = r.to_json();
        assert_eq!(j["questions"], 40);
        assert_eq!(j["phrase"]["found"], 10);
        // A report holds numbers only.
        assert!(!j.to_string().contains("oil"));
        // Another owner's search finds none of it.
        let other = ask(&ix, &s, "u", &Hashed, 1000).await.unwrap();
        assert_eq!(other.in_first_three, 0);
    }
}
