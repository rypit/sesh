use super::*;
use serde_json::json;

fn settings() -> SearchSettings {
    SearchSettings {
        passage_chars: 300,
        passage_overlap: 40,
        ..SearchSettings::default()
    }
}

fn opts<'a>() -> Options<'a> {
    Options {
        kind: None,
        item: None,
        limit: 8,
        rerank: false,
        min_similarity: 0.5,
        margin: None,
        without: None,
    }
}

async fn put(ix: &Index, owner: &str, kind: &str, r: &str, title: &str, body: &str) {
    ix.put(
        &settings(),
        Put {
            owner,
            kind,
            r#ref: r,
            title,
            fields: json!({}),
            body,
            ttl: None,
        },
        1000,
    )
    .await
    .unwrap();
}

async fn find(ix: &Index, owner: &str, q: &str) -> Found {
    ix.search(&settings(), owner, q, &opts(), &NoModels, 1000)
        .await
        .unwrap()
}

fn refs(f: &Found) -> Vec<&str> {
    f.hits.iter().map(|h| h.r#ref.as_str()).collect()
}

const MANUAL: &str = "Engine oil\n\nCheck the oil level with the engine warm and the car on level ground. \
Use only 5W-30 oil that meets the maker's specification.\n\n\
Timing belt\n\nThe timing belt is replaced every 120,000 km or ten years, whichever comes first. \
A worn belt can damage the engine beyond repair.\n\n\
Tyres\n\nThe tyre pressure is 2.3 bar at the front and 2.1 bar at the rear when the tyres are cold. \
Check the pressure every month and before a long journey.";

/// A models fake: vectors by a word list, scores by a preferred word.
struct Fake {
    axes: &'static [&'static str],
    likes: Option<&'static str>,
    slow: bool,
}

fn vector(axes: &[&str], text: &str) -> Vec<f32> {
    let t = query::tokens(text);
    let mut v: Vec<f32> = axes
        .iter()
        .map(|a| if t.contains(&a.to_string()) { 1.0 } else { 0.0 })
        .collect();
    v.push(0.05);
    normalise(v)
}

#[async_trait::async_trait]
impl Models for Fake {
    async fn embed_query(&self, text: &str) -> Option<Vec<f32>> {
        Some(vector(self.axes, text))
    }
    async fn rerank(&self, _: &str, passages: &[String]) -> Option<Vec<f32>> {
        if self.slow {
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        }
        let like = self.likes?;
        Some(
            passages
                .iter()
                .map(|p| if p.contains(like) { 0.9 } else { 0.1 })
                .collect(),
        )
    }
}

/// Embeds everything waiting, as the worker does.
async fn embed_all(ix: &Index, axes: &[&str]) {
    for (id, _, text) in ix.waiting("fake/3", 1000).await.unwrap() {
        ix.set_vector(id, &vector(axes, &text), "fake/3")
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn an_exact_phrase_finds_its_passage_first_with_its_place() {
    let ix = Index::memory();
    put(&ix, "alice", "note", "manual", "car-manual.pdf", MANUAL).await;
    put(
        &ix,
        "alice",
        "note",
        "belt",
        "",
        "The belt of my coat is at the timing shop.",
    )
    .await;
    let f = find(&ix, "alice", "\"timing belt is replaced every 120,000 km\"").await;
    let h = &f.hits[0];
    assert_eq!((h.kind.as_str(), h.r#ref.as_str()), ("note", "manual"));
    assert!(h.matched.phrase, "{:?}", h.matched);
    assert_eq!(h.title.as_data(), "car-manual.pdf");
    assert!(h.passage.as_data().contains("120,000 km"));
    // The place is where the passage is in the body.
    let there: String = MANUAL.chars().skip(h.from).take(h.to - h.from).collect();
    assert!(there.starts_with(&h.passage.as_data()[..20]));
    assert!(h.part >= 1);
    assert_eq!(
        h.read.as_deref(),
        Some(&*format!(
            "notes.read({{ref: \"manual\", from: {}}})",
            h.from
        ))
    );
    // The words in another order aren't the phrase.
    let f = find(&ix, "alice", "\"belt timing replaced\"").await;
    assert!(f.hits.iter().all(|h| !h.matched.phrase));
    assert!(!f.meaning && !f.reranked);
}

#[tokio::test]
async fn words_match_in_any_order_and_any_word_when_not_all() {
    let ix = Index::memory();
    put(&ix, "alice", "note", "manual", "", MANUAL).await;
    put(
        &ix,
        "alice",
        "note",
        "dentist",
        "",
        "The dentist is on Tuesday at nine.",
    )
    .await;
    let f = find(&ix, "alice", "pressure tyre front").await;
    assert!(f.hits[0].passage.as_data().contains("2.3 bar"));
    assert!(f.hits[0].matched.words);
    // Codes match as written.
    let f = find(&ix, "alice", "5W-30").await;
    assert!(f.hits[0].passage.as_data().contains("5W-30"));
    // Not every word is anywhere: any word that means something.
    let f = find(&ix, "alice", "is the dentist appointment due").await;
    assert_eq!(refs(&f), vec!["dentist"]);
    // Nothing related: nothing.
    assert!(find(&ix, "alice", "zebra giraffe").await.hits.is_empty());
    assert!(find(&ix, "alice", "\"\"").await.hits.is_empty());
}

#[tokio::test]
async fn a_title_and_short_fields_find_an_item() {
    let ix = Index::memory();
    ix.put(
        &settings(),
        Put {
            owner: "alice",
            kind: "note",
            r#ref: "scan-1",
            title: "scan-0042.pdf",
            fields: json!({"description": "the boiler's warranty", "subjects": ["heating", "warranty"], "pages": 3}),
            body: "Valid for five years from installation.",
            ttl: None,
        },
        1000,
    )
    .await
    .unwrap();
    let f = find(&ix, "alice", "boiler warranty").await;
    assert_eq!(f.hits[0].part, 0);
    assert_eq!(f.hits[0].fields["pages"], 3);
    assert_eq!(find(&ix, "alice", "heating").await.hits.len(), 1);
    assert_eq!(find(&ix, "alice", "scan 0042").await.hits.len(), 1);
}

#[tokio::test]
async fn one_person_never_finds_anothers_whatever_the_arguments() {
    let ix = Index::memory();
    put(
        &ix,
        "alice",
        "note",
        "a1",
        "alice's",
        "The alarm code is 4711.",
    )
    .await;
    put(&ix, "bob", "note", "b1", "bob's", "The alarm code is 9922.").await;
    for i in 0..12 {
        put(
            &ix,
            "bob",
            "note",
            &format!("b-many-{i}"),
            "",
            "The alarm code changed again.",
        )
        .await;
    }
    let f = find(&ix, "alice", "alarm code").await;
    assert_eq!(refs(&f), vec!["a1"]);
    // "More" counts only her own.
    assert!(!f.more);
    // Naming his item, his kind or his words finds nothing, and looks the
    // same as an item of hers that doesn't match.
    for o in [
        Options {
            item: Some("b1"),
            ..opts()
        },
        Options {
            item: Some("b1"),
            kind: Some("note"),
            ..opts()
        },
        Options {
            item: Some("no-such"),
            ..opts()
        },
    ] {
        let f = ix
            .search(&settings(), "alice", "alarm code", &o, &NoModels, 1000)
            .await
            .unwrap();
        assert!(f.hits.is_empty() && !f.more, "{o:?}");
    }
    let f = find(&ix, "alice", "\"9922\"").await;
    assert!(f.hits.is_empty());
    // An owner's name in the question is a word, nothing else.
    assert!(
        refs(&find(&ix, "alice", "bob alarm").await)
            .iter()
            .all(|r| *r == "a1")
    );
    // Removing all of hers leaves his.
    assert_eq!(ix.remove_all("alice", None).await.unwrap(), 1);
    assert_eq!(find(&ix, "bob", "\"9922\"").await.hits.len(), 1);
}

#[tokio::test]
async fn kinds_limits_and_more() {
    let ix = Index::memory();
    for i in 0..5 {
        put(
            &ix,
            "alice",
            "note",
            &format!("n{i}"),
            "",
            &format!("Recipe {i} needs flour and butter."),
        )
        .await;
    }
    put(&ix, "alice", "memory", "m1", "", "Mia doesn't eat butter.").await;
    let f = find(&ix, "alice", "butter").await;
    assert_eq!(f.hits.len(), 6);
    let only = |kind| Options {
        kind: Some(kind),
        ..opts()
    };
    let f = ix
        .search(
            &settings(),
            "alice",
            "butter",
            &only("memory"),
            &NoModels,
            1000,
        )
        .await
        .unwrap();
    assert_eq!(refs(&f), vec!["m1"]);
    // The passage is the fact: nothing more to read.
    assert_eq!(f.hits[0].read, None);
    let o = Options {
        limit: 2,
        ..only("note")
    };
    let f = ix
        .search(&settings(), "alice", "butter", &o, &NoModels, 1000)
        .await
        .unwrap();
    assert!(f.hits.len() == 2 && f.more);
    let o = Options {
        item: Some("n3"),
        ..opts()
    };
    let f = ix
        .search(&settings(), "alice", "butter", &o, &NoModels, 1000)
        .await
        .unwrap();
    assert_eq!(refs(&f), vec!["n3"]);
    // An unknown kind is refused, for searching and for putting.
    let err = ix
        .search(
            &settings(),
            "alice",
            "butter",
            &only("secrets"),
            &NoModels,
            1000,
        )
        .await;
    assert_eq!(err.unwrap_err(), "no such kind");
    let p = Put {
        owner: "alice",
        kind: "secrets",
        r#ref: "x",
        title: "",
        fields: json!({}),
        body: "b",
        ttl: None,
    };
    assert!(
        ix.put(&settings(), p, 1000)
            .await
            .unwrap_err()
            .contains("isn't a kind")
    );
    // A field can leave items out.
    ix.put(
        &settings(),
        Put {
            owner: "alice",
            kind: "memory",
            r#ref: "m2",
            title: "",
            fields: json!({"profile": true}),
            body: "Alice bakes with butter.",
            ttl: None,
        },
        1000,
    )
    .await
    .unwrap();
    let o = Options {
        without: Some("profile"),
        ..only("memory")
    };
    let f = ix
        .search(&settings(), "alice", "butter", &o, &NoModels, 1000)
        .await
        .unwrap();
    assert_eq!(refs(&f), vec!["m1"]);
}

#[tokio::test]
async fn an_item_is_replaced_whole_and_removed_completely() {
    let ix = Index::memory();
    put(
        &ix,
        "alice",
        "note",
        "n",
        "",
        "The plumber comes on Monday.",
    )
    .await;
    put(
        &ix,
        "alice",
        "note",
        "n",
        "",
        "The electrician comes on Friday.",
    )
    .await;
    assert!(find(&ix, "alice", "plumber").await.hits.is_empty());
    assert_eq!(find(&ix, "alice", "electrician").await.hits.len(), 1);
    let c = ix.status("t").await.unwrap();
    assert_eq!((c[0].items, c[0].passages), (1, 1));
    // The same reference under another kind is another item.
    put(
        &ix,
        "alice",
        "scrap",
        "n",
        "",
        "The electrician left a note.",
    )
    .await;
    assert_eq!(find(&ix, "alice", "electrician").await.hits.len(), 2);
    assert!(ix.remove("alice", "note", "n").await.unwrap());
    assert!(!ix.remove("alice", "note", "n").await.unwrap());
    assert!(
        !ix.remove("bob", "scrap", "n").await.unwrap(),
        "not his to remove"
    );
    assert_eq!(refs(&find(&ix, "alice", "electrician").await), vec!["n"]);
    assert_eq!(ix.remove_all("alice", Some("scrap")).await.unwrap(), 1);
    assert!(ix.status("t").await.unwrap().is_empty());
}

#[tokio::test]
async fn time_to_live_hides_then_prunes() {
    let ix = Index::memory();
    let s = settings();
    let item = |r: &'static str, kind: &'static str, ttl| Put {
        owner: "alice",
        kind,
        r#ref: r,
        title: "",
        fields: json!({}),
        body: "The parcel arrives soon.",
        ttl,
    };
    ix.put(&s, item("forever", "note", None), 1000)
        .await
        .unwrap();
    ix.put(&s, item("hour", "note", Some(3600)), 1000)
        .await
        .unwrap();
    // A kind's default applies when the put names none.
    ix.put(&s, item("default", "scrap", None), 1000)
        .await
        .unwrap();
    ix.put(&s, item("longer", "scrap", Some(7200)), 1000)
        .await
        .unwrap();
    let at = async |now| {
        let mut r: Vec<String> = ix
            .search(&s, "alice", "parcel", &opts(), &NoModels, now)
            .await
            .unwrap()
            .hits
            .into_iter()
            .map(|h| h.r#ref)
            .collect();
        r.sort();
        r
    };
    assert_eq!(at(1000).await, ["default", "forever", "hour", "longer"]);
    // Passed, it is never returned, even before the sweep.
    assert_eq!(at(1061).await, ["forever", "hour", "longer"]);
    assert_eq!(
        ix.status("t")
            .await
            .unwrap()
            .iter()
            .map(|c| c.expiring)
            .sum::<u64>(),
        3
    );
    assert_eq!(ix.sweep(1061).await.unwrap(), 1);
    assert_eq!(ix.sweep(4600).await.unwrap(), 1);
    assert_eq!(ix.pruned.load(Ordering::Relaxed), 2);
    assert_eq!(at(4600).await, ["forever", "longer"]);
    // Putting it again sets the time again.
    ix.put(&s, item("longer", "scrap", Some(100)), 8000)
        .await
        .unwrap();
    assert_eq!(at(8050).await, ["forever", "longer"]);
    assert_eq!(ix.sweep(9000).await.unwrap(), 1);
    assert_eq!(at(9000).await, ["forever"]);
}

#[tokio::test]
async fn meaning_finds_other_words_and_an_unrelated_question_finds_nothing() {
    let axes = &["oil", "lubricant", "belt", "tyre", "tyres"];
    let ix = Index::memory();
    put(&ix, "alice", "note", "manual", "", MANUAL).await;
    // Before anything is embedded, words still work.
    let fake = Fake {
        axes: &["oil", "lubricant"],
        likes: None,
        slow: false,
    };
    let f = ix
        .search(&settings(), "alice", "oil", &opts(), &fake, 1000)
        .await
        .unwrap();
    assert!(f.meaning && f.hits.iter().all(|h| !h.matched.meaning && h.matched.words));
    assert_eq!(
        ix.status("fake/3").await.unwrap()[0].waiting,
        ix.status("fake/3").await.unwrap()[0].passages
    );
    embed_all(&ix, axes).await;
    assert_eq!(ix.status("fake/3").await.unwrap()[0].waiting, 0);
    // "lubricant" is in no passage; the fake's vectors put it beside "oil".
    struct Near;
    #[async_trait::async_trait]
    impl Models for Near {
        async fn embed_query(&self, _: &str) -> Option<Vec<f32>> {
            Some(vector(
                &["oil", "lubricant", "belt", "tyre", "tyres"],
                "oil",
            ))
        }
        async fn rerank(&self, _: &str, _: &[String]) -> Option<Vec<f32>> {
            None
        }
    }
    let f = ix
        .search(&settings(), "alice", "lubricant", &opts(), &Near, 1000)
        .await
        .unwrap();
    assert!(f.hits[0].passage.as_data().contains("oil level"));
    assert_eq!(f.hits[0].matched.names(), vec!["meaning"]);
    // Found by words and by meaning ranks above either alone.
    let f = ix
        .search(&settings(), "alice", "oil", &opts(), &Near, 1000)
        .await
        .unwrap();
    assert_eq!(f.hits[0].matched.names(), vec!["words", "meaning"]);
    // Nothing close in meaning and no shared word: nothing.
    let far = Fake {
        axes,
        likes: None,
        slow: false,
    };
    let f = ix
        .search(&settings(), "alice", "zebra", &opts(), &far, 1000)
        .await
        .unwrap();
    assert!(f.hits.is_empty() && f.meaning);
    // A rebuild marks every passage again; the old vectors still serve.
    assert_eq!(ix.rebuild(Some("bob")).await.unwrap(), 0);
    assert!(ix.rebuild(None).await.unwrap() > 0);
    assert!(ix.status("fake/3").await.unwrap()[0].waiting > 0);
    let f = ix
        .search(&settings(), "alice", "lubricant", &opts(), &Near, 1000)
        .await
        .unwrap();
    assert!(!f.hits.is_empty());
    // Unchanged text keeps its vectors when the item is put again.
    embed_all(&ix, axes).await;
    put(&ix, "alice", "note", "manual", "", MANUAL).await;
    assert_eq!(ix.status("fake/3").await.unwrap()[0].waiting, 0);
}

#[tokio::test]
async fn the_reranker_orders_within_tiers_and_search_answers_without_it() {
    let ix = Index::memory();
    put(
        &ix,
        "alice",
        "note",
        "a",
        "",
        "The oil filter is changed with the oil.",
    )
    .await;
    put(
        &ix,
        "alice",
        "note",
        "b",
        "",
        "The level of olive oil in the pantry bottle is low.",
    )
    .await;
    put(
        &ix,
        "alice",
        "note",
        "c",
        "",
        "Check the oil level monthly; oil level low means a leak.",
    )
    .await;
    let o = Options {
        rerank: true,
        ..opts()
    };
    let s = settings();
    // The reranker prefers the pantry; no phrase was quoted.
    let pantry = Fake {
        axes: &[],
        likes: Some("pantry"),
        slow: false,
    };
    let f = ix
        .search(&s, "alice", "oil", &o, &pantry, 1000)
        .await
        .unwrap();
    assert!(f.reranked);
    assert_eq!(f.hits[0].r#ref, "b");
    // With a quoted phrase, the passage holding it stays first.
    let f = ix
        .search(&s, "alice", "\"oil level\"", &o, &pantry, 1000)
        .await
        .unwrap();
    assert_eq!(refs(&f), ["c", "b"]);
    assert!(f.hits[0].matched.phrase && !f.hits[1].matched.phrase);
    // No reranker, or one that fails: the fused order, and the reply says so.
    let none = Fake {
        axes: &[],
        likes: None,
        slow: false,
    };
    let f = ix
        .search(&s, "alice", "oil", &o, &none, 1000)
        .await
        .unwrap();
    assert!(!f.reranked && f.hits.len() == 3);
    // A slow one is given up on within the budget.
    let slow = Fake {
        axes: &[],
        likes: Some("pantry"),
        slow: true,
    };
    let quick = SearchSettings {
        rerank_ms: 100,
        ..settings()
    };
    let t = std::time::Instant::now();
    let f = ix
        .search(&quick, "alice", "oil", &o, &slow, 1000)
        .await
        .unwrap();
    assert!(!f.reranked && f.hits.len() == 3);
    assert!(t.elapsed() < std::time::Duration::from_secs(2));
    assert_eq!(ix.rerank_skipped.load(Ordering::Relaxed), 2);
    // Not asked to rerank, it isn't called and nothing is skipped.
    let f = ix
        .search(&s, "alice", "oil", &opts(), &pantry, 1000)
        .await
        .unwrap();
    assert!(!f.reranked);
    assert_eq!(ix.rerank_skipped.load(Ordering::Relaxed), 2);
}

#[tokio::test]
async fn every_registered_kind_can_be_put_found_and_removed() {
    let ix = Index::memory();
    for k in kinds::KINDS {
        put(&ix, "alice", k.name, "r", "", "A sentence about marmalade.").await;
        let o = Options {
            kind: Some(k.name),
            ..opts()
        };
        let f = ix
            .search(&settings(), "alice", "marmalade", &o, &NoModels, 1000)
            .await
            .unwrap();
        assert_eq!(f.hits.len(), 1, "{}", k.name);
        assert_eq!(f.hits[0].kind, k.name);
        assert!(ix.remove("alice", k.name, "r").await.unwrap());
    }
    assert!(ix.status("t").await.unwrap().is_empty());
}

#[tokio::test]
async fn status_counts_and_nothing_else() {
    let ix = Index::memory();
    put(&ix, "bob", "note", "x", "secret title", "secret words").await;
    put(&ix, "alice", "note", "manual", "", MANUAL).await;
    put(&ix, "alice", "memory", "m", "", "A fact.").await;
    let c = ix.status("t").await.unwrap();
    assert_eq!(
        c.iter()
            .map(|c| (c.owner.as_str(), c.kind.as_str(), c.items))
            .collect::<Vec<_>>(),
        vec![
            ("alice", "memory", 1),
            ("alice", "note", 1),
            ("bob", "note", 1)
        ]
    );
    assert!(c[1].passages > 1);
    assert!(!format!("{c:?}").contains("secret"));
}

#[test]
fn vectors_are_normalised_and_written_for_pgvector() {
    let v = normalise(vec![3.0, 4.0]);
    assert!((v[0] - 0.6).abs() < 1e-6 && (cosine(&v, &v) - 1.0).abs() < 1e-6);
    assert_eq!(literal(&[0.5, -1.0]), "[0.5,-1]");
    assert_eq!(normalise(vec![0.0, 0.0]), vec![0.0, 0.0]);
    assert_eq!(
        fields_text(&json!({"a": "one", "b": ["two", 3], "c": true})),
        "one\ntwo"
    );
}
