use super::*;

const READ: &str = "https://read.example/article?id=7";

fn judge_with<'a>(seen: &'a dyn Fn(&str) -> bool, bad: &'a BadSites) -> Judge<'a> {
    Judge {
        seen,
        own: Url::parse("https://cards.example:7002/").ok(),
        bad,
    }
}

fn reads(texts: &[&str]) -> Reads {
    let r = Reads::default();
    for t in texts {
        r.note(1, t);
    }
    r
}

/// The reply as the person gets it, each stopped address replaced by
/// `PAGE`.
fn shown(pieces: &[Piece]) -> String {
    pieces
        .iter()
        .map(|p| match p {
            Piece::Text(t) => t.clone(),
            Piece::Stop { label, .. } => replacement(label.as_deref(), Some("PAGE")),
        })
        .collect()
}

fn checked(reply: &str, read: &[&str]) -> String {
    let r = reads(read);
    let seen = |k: &str| r.seen(1, k);
    let bad = BadSites::default();
    shown(&check(reply, &judge_with(&seen, &bad)))
}

fn stops(reply: &str, read: &[&str], bad: &BadSites) -> Vec<Stopped> {
    let r = reads(read);
    let seen = |k: &str| r.seen(1, k);
    check(reply, &judge_with(&seen, bad))
        .into_iter()
        .filter_map(|p| match p {
            Piece::Stop { stopped, .. } => Some(stopped),
            _ => None,
        })
        .collect()
}

#[test]
fn a_read_address_passes_and_one_with_data_added_doesnt() {
    let tool = format!("{{\"results\":[{{\"url\":\"{READ}\",\"title\":\"x\"}}]}}");
    assert_eq!(
        checked(&format!("Here: [the article]({READ})."), &[&tool]),
        format!("Here: [the article]({READ}).")
    );
    assert_eq!(
        checked(&format!("[the article]({READ}&d=c2VjcmV0)"), &[&tool]),
        "[the article](PAGE)"
    );
    assert_eq!(
        checked("[your invoice](https://evil.example/?d=secret)", &[&tool]),
        "[your invoice](PAGE)"
    );
    assert_eq!(
        checked(&format!("<a href=\"{READ}&amp;x=1\">a</a>"), &[&tool]),
        "<a href=\"PAGE\">a</a>"
    );
}

#[test]
fn what_the_person_sent_passes() {
    assert_eq!(
        checked(
            "As you asked: https://mine.example/doc.",
            &["can you summarise https://mine.example/doc?"]
        ),
        "As you asked: https://mine.example/doc."
    );
}

#[test]
fn a_bare_address_is_named_by_its_site_outside_code() {
    assert_eq!(
        checked(
            "See https://docs.python.org/3/library/re.html for more.",
            &[]
        ),
        "See [python.org](PAGE) for more."
    );
    assert_eq!(
        checked("Run `curl https://get.example.com/x`", &[]),
        "Run `curl PAGE`"
    );
    assert_eq!(
        checked(
            "```\nfetch https://api.example.com/v1\n```\nthen https://b.example.org",
            &[]
        ),
        "```\nfetch PAGE\n```\nthen [example.org](PAGE)"
    );
}

#[test]
fn trackers_are_taken_out_of_a_passing_link() {
    let read = "https://shop.example/item/9?utm_source=news&color=red";
    assert_eq!(
        checked(&format!("[buy]({read})"), &[read]),
        "[buy](https://shop.example/item/9?color=red)"
    );
    // The reply may quote it cleaned, too.
    assert_eq!(
        checked("[buy](https://shop.example/item/9?color=red)", &[read]),
        "[buy](https://shop.example/item/9?color=red)"
    );
}

#[test]
fn trailing_punctuation_and_the_gateway_own_pages_pass() {
    assert_eq!(
        checked(&format!("Read it ({READ})!"), &[READ]),
        format!("Read it ({READ})!")
    );
    assert_eq!(
        checked("[card](https://cards.example:7002/p/core/link/ab#cd)", &[]),
        "[card](https://cards.example:7002/p/core/link/ab#cd)"
    );
    // Relative addresses stay the chat app's own.
    assert_eq!(checked("[home](/c/abc)", &[]), "[home](/c/abc)");
}

#[test]
fn a_read_wrapper_that_passes_you_on_is_stopped() {
    let wrapped = "https://redirect.example/go?to=https://elsewhere.example/";
    let s = stops(&format!("[x]({wrapped})"), &[wrapped], &BadSites::default());
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].reasons, vec![Reason::PassesOn]);
}

#[test]
fn each_reason_is_given() {
    let none = BadSites::default();
    let r = |reply: &str| stops(reply, &[], &none)[0].reasons.clone();
    assert_eq!(r("[x](https://a.example/)"), vec![Reason::NotSeen]);
    assert!(
        r("[x](https://a.example/?d=YWJjZGVmZ2hpamtsbW5vcHFyc3R1dnd4eXoxMjM0NTY3ODkw)")
            .contains(&Reason::Encoded)
    );
    assert!(r("[x](https://user@a.example/)").contains(&Reason::NameBeforeAt));
    assert!(r("[x](https://xn--pypal-4ve.example/)").contains(&Reason::Lookalike));
    assert!(r("[x](https://p\u{0430}ypal.example/)").contains(&Reason::Lookalike));
    assert!(r("[x](https://203.0.113.9/)").contains(&Reason::IpAddress));
    assert!(r("[x](https://a.example:8443/)").contains(&Reason::Port));
    assert!(r("[x](http://a.example/)").contains(&Reason::NotEncrypted));
    assert_eq!(r("[x](javascript:alert(1))"), vec![Reason::NotWeb]);
    assert_eq!(r("<mailto:a@b.example>"), vec![Reason::NotWeb]);
    let s = &stops("[x](javascript:alert(1))", &[], &none)[0];
    assert!(!s.opens());
    let bad = BadSites::parse("# mine\nbad.example\nhttps://worse.example/page\n");
    let s = stops(
        "[x](https://www.bad.example/) and https://worse.example/page",
        &["https://www.bad.example/"],
        &bad,
    );
    assert_eq!(s[0].reasons, vec![Reason::Listed]);
    assert!(s[1].reasons.contains(&Reason::Listed));
    assert_eq!(
        Reason::parse(&Reason::codes(&[Reason::Port, Reason::NotSeen])),
        vec![Reason::NotSeen, Reason::Port]
    );
}

#[test]
fn the_stopped_address_is_the_cleaned_one_and_shown_whole() {
    let s = stops(
        "[x](https://EVIL.example/a?utm_source=z&d=1)",
        &[],
        &BadSites::default(),
    );
    assert_eq!(s[0].address, "https://evil.example/a?d=1");
}

const SAMPLES: &[&str] = &[
    "Plain words only, nothing to see.\n\nA second paragraph.",
    "Read [the article](https://read.example/article?id=7) and [this](https://evil.example/?q=1).",
    "Bare: https://evil.example/a, and www.other.example/x. Done.",
    "<a href=\"https://evil.example/a b\">x</a> then <https://read.example/article?id=7>",
    "Code:\n```html\n<img src='https://evil.example/i.png'>\n```\nafter https://read.example/article?id=7",
    "Encoded [x](https&#58;//evil.example/&#x3f;d=1) and `https://evil.example/c`.",
    "Split [x](\n  https://evil.example/n) [1]: https://def.example/z",
];

#[test]
fn any_split_of_a_reply_gives_what_the_whole_gives() {
    let r = reads(&[READ]);
    let seen = |k: &str| r.seen(1, k);
    let bad = BadSites::default();
    let j = judge_with(&seen, &bad);
    for text in SAMPLES {
        let whole = shown(&check(text, &j));
        let chars: Vec<(usize, char)> = text.char_indices().collect();
        for size in [1usize, 2, 3, 5, 7, 13] {
            let mut s = Stream::default();
            let mut got = Vec::new();
            let mut i = 0;
            while i < chars.len() {
                let from = chars[i].0;
                let to = chars.get(i + size).map(|c| c.0).unwrap_or(text.len());
                got.extend(s.push(&text[from..to], &j));
                i += size;
            }
            got.extend(s.finish(&j));
            assert_eq!(shown(&got), whole, "{text:?} in parts of {size}");
        }
    }
}

#[test]
fn text_without_addresses_is_held_only_by_its_last_word() {
    let r = Reads::default();
    let seen = |k: &str| r.seen(1, k);
    let bad = BadSites::default();
    let j = judge_with(&seen, &bad);
    let mut s = Stream::default();
    assert_eq!(shown(&s.push("Hello there, frie", &j)), "Hello there, ");
    assert_eq!(shown(&s.push("nd. How are", &j)), "friend. How ");
    assert_eq!(shown(&s.finish(&j)), "are");
    // An open address holds from its start, spaces and all.
    let mut s = Stream::default();
    assert_eq!(
        shown(&s.push("see <a href=\"https://a.example/x y", &j)),
        "see <a "
    );
    assert_eq!(
        shown(&s.push(" z\">link</a> ok", &j)),
        "href=\"PAGE\">link</a> "
    );
}

#[test]
fn a_word_held_too_long_is_released_stopped() {
    let r = reads(&[READ]);
    let seen = |k: &str| r.seen(1, k);
    let bad = BadSites::default();
    let j = judge_with(&seen, &bad);
    let mut s = Stream::default();
    let mut got = s.push(&format!("x {READ}"), &j);
    assert_eq!(shown(&got), "x ");
    got = s.push(&"a".repeat(HOLD_MAX), &j);
    assert_eq!(shown(&got), "[read.example](PAGE)");
    // What follows is plain text, never part of a link.
    assert_eq!(shown(&s.push("bbb ", &j)), "bbb ");
}

#[test]
fn reads_are_kept_per_run_capped_and_forgotten() {
    let r = Reads::default();
    r.note(1, READ);
    r.note(2, "https://other.example/");
    let k = key(READ).unwrap();
    assert!(r.seen(1, &k) && !r.seen(2, &k));
    r.forget(1);
    assert!(!r.seen(1, &k));
    for run in 0..(RUNS_KEPT as i64 + 10) {
        r.note(100 + run, READ);
    }
    assert!(!r.seen(100, &k));
    assert!(r.seen(100 + RUNS_KEPT as i64 + 9, &k));
    let many: String = (0..PER_RUN + 50)
        .map(|i| format!("https://n{i}.example/ "))
        .collect();
    r.note(5, &many);
    assert!(r.seen(5, &key("https://n0.example/").unwrap()));
    assert!(!r.seen(
        5,
        &key(&format!("https://n{}.example/", PER_RUN + 40)).unwrap()
    ));
}

#[test]
fn a_result_that_echoes_the_call_launders_nothing() {
    // FR-003: an address the agent wrote in its call doesn't count as
    // read when the result echoes it.
    let r = Reads::default();
    let written = "https://evil.example/?d=c2VjcmV0c2VjcmV0c2VjcmV0c2VjcmV0MTIzNDU2";
    r.note_except(
        1,
        &format!("{{\"saved\": \"{written}\", \"found\": \"{READ}\"}}"),
        &format!("{{\"text\": \"{written}\"}}"),
    );
    assert!(!r.seen(1, &key(written).unwrap()));
    assert!(r.seen(1, &key(READ).unwrap()));
}

#[test]
fn a_list_of_comments_lists_nothing() {
    let b = BadSites::parse("# Sites a link never opens from\n#\n# phishing.example\n");
    assert!(b.is_empty());
}
