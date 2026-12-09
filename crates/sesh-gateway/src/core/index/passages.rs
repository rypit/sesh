//! Splitting an item into passages (specs/027 research.md R5). Places are
//! counted in characters of the body, so they mean the same in any
//! language.

use sesh_core::SearchSettings;

/// One passage of an item. `seq` 0 is the title and short fields; the
/// body's passages follow from 1. `starts..ends` is the range in the
/// body, in characters (0..0 for `seq` 0).
#[derive(Debug, Clone, PartialEq)]
pub struct Passage {
    pub seq: u32,
    pub starts: usize,
    pub ends: usize,
    pub text: String,
}

/// The passages of an item, and whether its body was cut at the limit.
pub fn split(title: &str, fields: &str, body: &str, s: &SearchSettings) -> (Vec<Passage>, bool) {
    let mut out = vec![];
    let head = [title.trim(), fields.trim()]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if !head.is_empty() {
        out.push(Passage {
            seq: 0,
            starts: 0,
            ends: 0,
            text: head,
        });
    }
    let chars: Vec<char> = body.chars().collect();
    let (size, overlap) = (s.passage_chars.max(1), s.passage_overlap);
    let mut start = 0;
    let mut cut = false;
    while start < chars.len() {
        // Leading blank space belongs to no passage.
        while start < chars.len() && chars[start].is_whitespace() {
            start += 1;
        }
        if start >= chars.len() {
            break;
        }
        if out.iter().filter(|p| p.seq > 0).count() >= s.max_passages {
            cut = true;
            break;
        }
        let limit = (start + size).min(chars.len());
        let end = if limit == chars.len() {
            limit
        } else {
            boundary(&chars, start + size / 2, limit)
        };
        let text: String = chars[start..end].iter().collect();
        out.push(Passage {
            seq: out.iter().filter(|p| p.seq > 0).count() as u32 + 1,
            starts: start,
            ends: end,
            text: text.trim_end().to_string(),
        });
        if end == chars.len() {
            break;
        }
        // The next passage starts a little before this one's end, at the
        // start of a word.
        let mut next = end.saturating_sub(overlap).max(start + 1);
        while next < end && !chars[next - 1].is_whitespace() {
            next += 1;
        }
        start = next;
    }
    (out, cut)
}

/// Where to end a passage in `from..limit`: after the last paragraph
/// break, else line break, else sentence end, else space, else `limit`.
fn boundary(chars: &[char], from: usize, limit: usize) -> usize {
    let last = |f: &dyn Fn(usize) -> bool| (from..limit).rev().find(|i| f(*i)).map(|i| i + 1);
    last(&|i| chars[i] == '\n' && i > 0 && chars[i - 1] == '\n')
        .or_else(|| last(&|i| chars[i] == '\n'))
        .or_else(|| {
            last(&|i| {
                chars[i].is_whitespace() && i > 0 && matches!(chars[i - 1], '.' | '!' | '?' | '。')
            })
        })
        .or_else(|| last(&|i| chars[i].is_whitespace()))
        .unwrap_or(limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(chars: usize, overlap: usize, max: usize) -> SearchSettings {
        SearchSettings {
            passage_chars: chars,
            passage_overlap: overlap,
            max_passages: max,
            ..SearchSettings::default()
        }
    }

    #[test]
    fn a_short_item_is_one_passage_and_its_title_is_passage_zero() {
        let s = SearchSettings::default();
        let (p, cut) = split("", "", "Mia's school starts at 8:15.", &s);
        assert!(!cut);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].seq, p[0].starts, p[0].ends), (1, 0, 28));
        let (p, _) = split("car-manual.pdf", "the manual of the car", "Body.", &s);
        assert_eq!(p[0].seq, 0);
        assert_eq!(p[0].text, "car-manual.pdf\nthe manual of the car");
        assert_eq!((p[1].seq, p[1].text.as_str()), (1, "Body."));
        // Nothing at all is no passages.
        assert!(split("", " ", " \n ", &s).0.is_empty());
    }

    #[test]
    fn a_long_body_is_split_at_paragraphs_with_overlap_and_places() {
        let para =
            |n: usize| format!("Paragraph {n} says something about the engine oil. ").repeat(4);
        let body = (0..10).map(para).collect::<Vec<_>>().join("\n\n");
        let s = settings(400, 60, 100);
        let (p, cut) = split("", "", &body, &s);
        assert!(!cut && p.len() > 5, "{}", p.len());
        let chars: Vec<char> = body.chars().collect();
        for (i, x) in p.iter().enumerate() {
            assert_eq!(x.seq as usize, i + 1);
            assert!(x.ends - x.starts <= 400);
            // The place is where the text is.
            let there: String = chars[x.starts..x.ends].iter().collect();
            assert_eq!(there.trim_end(), x.text);
            // A passage starts at the start of a word.
            assert!(x.starts == 0 || chars[x.starts - 1].is_whitespace());
            if i > 0 {
                assert!(x.starts < p[i - 1].ends, "overlap");
                assert!(x.starts > p[i - 1].starts, "progress");
            }
        }
        assert_eq!(p.last().unwrap().ends, chars.len());
        // The first break is at a paragraph's end.
        assert!(p[0].text.ends_with("oil."), "{:?}", p[0].text);
    }

    #[test]
    fn places_count_characters_not_bytes_and_text_without_spaces_still_splits() {
        let body = "ö".repeat(1000);
        let (p, _) = split("", "", &body, &settings(300, 50, 100));
        assert!(p.len() >= 4);
        assert!(p.iter().all(|x| x.text.chars().count() <= 300));
        assert_eq!(p.last().unwrap().ends, 1000);
    }

    #[test]
    fn a_body_past_the_limit_is_cut_and_says_so() {
        let body = "word ".repeat(2000);
        let (p, cut) = split("t", "", &body, &settings(200, 20, 3));
        assert!(cut);
        assert_eq!(p.iter().filter(|x| x.seq > 0).count(), 3);
        assert_eq!(p[0].seq, 0);
    }
}
