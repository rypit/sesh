//! A question, as the gateway reads it, and how the ways of matching are
//! combined (specs/027 research.md R3). The gateway parses the question
//! itself: quoted text is a phrase, the rest are words. Nothing is passed
//! to a query language.

use std::collections::HashMap;

/// At most this many quoted phrases count; further quotes are words.
pub const PHRASES_MAX: usize = 4;
/// Reciprocal rank fusion's constant.
const RRF_K: f64 = 60.0;

/// A parsed question.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Parsed {
    /// Text that must appear as written, together and in order.
    pub phrases: Vec<String>,
    /// Every word of the question, quoted or not, without the quotes.
    pub words: String,
}

/// Reads the quotes out of a question. An unclosed quote quotes nothing.
pub fn parse(query: &str) -> Parsed {
    let q: String = query
        .chars()
        .map(|c| {
            if matches!(c, '“' | '”' | '„' | '«' | '»') {
                '"'
            } else {
                c
            }
        })
        .collect();
    let parts: Vec<&str> = q.split('"').collect();
    let closed = parts.len() % 2 == 1;
    let mut phrases = vec![];
    for (i, part) in parts.iter().enumerate() {
        let quoted = i % 2 == 1 && (closed || i + 1 < parts.len());
        if quoted && phrases.len() < PHRASES_MAX && !tokens(part).is_empty() {
            phrases.push(part.split_whitespace().collect::<Vec<_>>().join(" "));
        }
    }
    Parsed {
        phrases,
        words: parts
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// A text's words as written: lowercased, split at anything that isn't a
/// letter or a digit, no stemming, in any language that spaces its words.
pub fn tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

/// Words long enough to mean something, for the any-word fallback.
pub fn content_words(s: &str) -> Vec<String> {
    tokens(s)
        .into_iter()
        .filter(|w| w.chars().count() >= 4)
        .collect()
}

/// Whether `phrase`'s words appear in `text` together and in order.
pub fn has_phrase(text: &[String], phrase: &[String]) -> bool {
    !phrase.is_empty() && text.windows(phrase.len()).any(|w| w == phrase)
}

/// How a result matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Matched {
    pub phrase: bool,
    pub words: bool,
    pub meaning: bool,
}

impl Matched {
    pub fn names(&self) -> Vec<&'static str> {
        [
            (self.phrase, "phrase"),
            (self.words, "words"),
            (self.meaning, "meaning"),
        ]
        .into_iter()
        .filter_map(|(on, n)| on.then_some(n))
        .collect()
    }
}

/// The three candidate lists, each best first, by passage id.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lists {
    pub phrase: Vec<i64>,
    pub words: Vec<i64>,
    pub meaning: Vec<i64>,
}

/// The candidates in fused order: reciprocal rank fusion over the three
/// lists with the phrase list counted twice, then passages holding every
/// quoted phrase before the rest. A passage in no list isn't a candidate.
pub fn fuse(lists: &Lists) -> Vec<(i64, Matched)> {
    let mut score: HashMap<i64, f64> = HashMap::new();
    let mut seen: Vec<i64> = vec![];
    for list in [&lists.phrase, &lists.phrase, &lists.words, &lists.meaning] {
        for (rank, id) in list.iter().enumerate() {
            if !score.contains_key(id) {
                seen.push(*id);
            }
            *score.entry(*id).or_default() += 1.0 / (RRF_K + rank as f64 + 1.0);
        }
    }
    let mut out: Vec<(i64, Matched)> = seen
        .into_iter()
        .map(|id| {
            (
                id,
                Matched {
                    phrase: lists.phrase.contains(&id),
                    words: lists.words.contains(&id),
                    meaning: lists.meaning.contains(&id),
                },
            )
        })
        .collect();
    // A stable sort: equal scores keep the order they were first seen in.
    out.sort_by(|a, b| {
        b.1.phrase.cmp(&a.1.phrase).then(
            score[&b.0]
                .partial_cmp(&score[&a.0])
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
    out
}

/// Reorders the first `scores.len()` candidates by the reranker's scores,
/// best first, keeping phrase matches before the rest: a passage that
/// holds a quoted phrase never ends below one that doesn't.
pub fn rerank(fused: &mut [(i64, Matched)], scores: &[f32]) {
    let n = scores.len().min(fused.len());
    let mut head: Vec<((i64, Matched), f32)> = fused[..n]
        .iter()
        .copied()
        .zip(scores.iter().copied())
        .collect();
    head.sort_by(|a, b| {
        b.0.1
            .phrase
            .cmp(&a.0.1.phrase)
            .then(b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal))
    });
    for (slot, (c, _)) in fused[..n].iter_mut().zip(head) {
        *slot = c;
    }
}

/// The meaning matches within `margin` of the best one, best first: a
/// weak match behind a strong one is dropped (specs/011 research.md R2).
pub fn near_best(mut scored: Vec<(f64, i64)>, margin: Option<f64>) -> Vec<i64> {
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let best = scored.first().map(|x| x.0).unwrap_or(0.0);
    scored
        .into_iter()
        .filter(|(c, _)| margin.is_none_or(|m| *c >= best - m))
        .map(|(_, id)| id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_are_phrases_and_everything_is_words() {
        let p = parse("how do I \"check the oil level\" in winter");
        assert_eq!(p.phrases, vec!["check the oil level"]);
        assert_eq!(p.words, "how do I check the oil level in winter");
        // Curly quotes, two phrases, odd spacing.
        let p = parse("“timing  belt” and \"120,000 km\"");
        assert_eq!(p.phrases, vec!["timing belt", "120,000 km"]);
        // An unclosed quote quotes nothing; an empty one neither.
        assert!(parse("the \"oil level").phrases.is_empty());
        assert_eq!(parse("the \"oil level").words, "the oil level");
        assert!(parse("\"\" \" - \" oil").phrases.is_empty());
        // A closed phrase before an unclosed quote still counts.
        assert_eq!(parse("\"a b\" and \"c").phrases, vec!["a b"]);
        // Only so many phrases.
        let many = (0..6)
            .map(|i| format!("\"p{i} x\""))
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(parse(&many).phrases.len(), PHRASES_MAX);
        // Nothing in a question is an operator.
        let p = parse("oil & !filter | (belt) <-> :*");
        assert!(p.phrases.is_empty());
        assert_eq!(tokens(&p.words), vec!["oil", "filter", "belt"]);
    }

    #[test]
    fn words_match_as_written_in_any_language() {
        assert_eq!(
            tokens("5W-30 Öl für den Motor"),
            vec!["5w", "30", "öl", "für", "den", "motor"]
        );
        let text = tokens("Check the oil level with the engine warm.");
        assert!(has_phrase(&text, &tokens("oil level")));
        assert!(!has_phrase(&text, &tokens("level oil")));
        assert!(!has_phrase(&text, &tokens("oil levels")), "no stemming");
        assert!(!has_phrase(&text, &[]));
        assert_eq!(content_words("is the belt due"), vec!["belt"]);
    }

    #[test]
    fn found_more_ways_ranks_higher_and_phrases_count_twice() {
        // 1 is in words and meaning; 2 only first by words; 3 only by meaning.
        let l = Lists {
            phrase: vec![],
            words: vec![2, 1],
            meaning: vec![3, 1],
        };
        let f = fuse(&l);
        assert_eq!(f[0].0, 1, "{f:?}");
        assert!(f[0].1.words && f[0].1.meaning && !f[0].1.phrase);
        assert_eq!(f.len(), 3);
        // A phrase match comes before a passage found by both other ways.
        let l = Lists {
            phrase: vec![9],
            words: vec![1, 2, 9],
            meaning: vec![1, 2],
        };
        let f = fuse(&l);
        assert_eq!(f.iter().map(|x| x.0).collect::<Vec<_>>(), vec![9, 1, 2]);
        assert_eq!(f[0].1.names(), vec!["phrase", "words"]);
        assert!(fuse(&Lists::default()).is_empty());
    }

    #[test]
    fn reranking_never_puts_a_phrase_match_below_another_passage() {
        let m = |phrase| Matched {
            phrase,
            words: true,
            meaning: false,
        };
        let mut fused = vec![
            (1, m(true)),
            (2, m(true)),
            (3, m(false)),
            (4, m(false)),
            (5, m(false)),
        ];
        // The reranker likes 4 best, then 2; it scored only the first four.
        rerank(&mut fused, &[0.1, 0.5, 0.2, 0.9]);
        assert_eq!(
            fused.iter().map(|x| x.0).collect::<Vec<_>>(),
            vec![2, 1, 4, 3, 5]
        );
        // No scores: the fused order stays.
        rerank(&mut fused, &[]);
        assert_eq!(fused[0].0, 2);
    }

    #[test]
    fn a_weak_meaning_match_behind_a_strong_one_is_dropped() {
        let scored = vec![(0.80, 1), (0.93, 2), (0.90, 3)];
        assert_eq!(near_best(scored.clone(), Some(0.05)), vec![2, 3]);
        assert_eq!(near_best(scored, None), vec![2, 3, 1]);
    }
}
