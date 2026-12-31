//! The cards of every registered feature (moved from the core's
//! `cards/tests.rs` and `cards/model/mod.rs`, specs/116): the gallery's
//! pages, each ask's card, the browser's live view, and a card that
//! opens another.

use serde_json::{Value, json};
use sesh_gateway_core::cards::model::PHONE_HEIGHT;
use sesh_gateway_core::cards::*;
use sesh_gateway_core::declare::{Does, Feature};
use sesh_gateway_core::testing::kept;
use sesh_gateway_core::testing::world::{Pressed, world};

#[test]
fn every_card_in_the_gallery_draws_safely_and_its_page_needs_no_network() {
    // L-CRD-048 (a gallery page needs no script, link or network): the
    // screenshots' pages, every declared card's fixtures, every sample of
    // every ask, every session's live view and the core's own, with plain
    // and hostile text.
    let all = gallery(crate::REGISTRY);
    let stems: Vec<&str> = all.iter().map(|s| s.stem.as_str()).collect();
    for want in [
        "core/ask-done",
        "core/ask-declined",
        "core/ask-expired",
        "core/login",
        "core/login-stored",
        "core/login-used",
        "browser/live",
        "browser/live-waiting",
        "browser/live-taken-over",
        "browser/live-ended",
        "browser/live-idle",
        "browser/live-over",
        "browser/live-over-stopped",
        "browser/live-over-bare",
        "browser/ask-submit-form",
        "browser/ask-upload-file",
        "browser/ask-login-first",
        "news/ask-add-feed",
        "schedule/ask-propose-weekly",
        "schedule/ask-propose-times",
        "schedule/ask-change-later",
        "schedule/ask-cancel-weekly",
    ] {
        assert!(stems.contains(&want), "{want} in {stems:?}");
    }
    let mut unique = stems.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), stems.len(), "a stem twice: {stems:?}");
    for f in crate::REGISTRY {
        for c in f.offers.cards {
            assert!(
                stems
                    .iter()
                    .any(|s| s.starts_with(&format!("{}/{}", f.id, c.id)))
            );
        }
        // Every action that may ask has its own ask drawn, in its own
        // words, for each of its samples.
        for a in f.offers.actions {
            let Does::Change(c) = &a.does else { continue };
            let Some(p) = c.ask.prompt() else { continue };
            assert!(!p.samples.is_empty(), "{}.{}", f.id, a.id);
            for sample in p.samples {
                let stem = format!("{}/ask-{}-{}", f.id, a.id, sample.name);
                let shot = all.iter().find(|s| s.stem == stem).expect(&stem);
                let html = shot.html();
                for w in [&p.question, &p.yes, &p.no] {
                    assert!(html.contains(&kept::html(w)), "{stem}: {}", w.text());
                }
                for ch in p.choices {
                    assert!(html.contains(&kept::html(&ch.label)), "{stem}");
                }
                // A rule is offered only where one may answer the call
                // (specs/071: `Ask::RuleIf`).
                if c.rule_may(&(sample.args)()) {
                    assert!(html.contains("Always allow"), "{stem}");
                } else {
                    assert!(!html.contains("Always allow"), "{stem}");
                }
            }
        }
    }
    // The quiet-hours choice is the person's, drawn on the schedule's ask.
    let propose = all
        .iter()
        .find(|s| s.stem == "schedule/ask-propose-weekly")
        .unwrap()
        .html();
    assert!(propose.contains("It may notify me during quiet hours"));
    assert!(propose.contains("This chat"), "{propose}");
    for shot in &all {
        let stem = &shot.stem;
        model::render::check(&shot.html()).unwrap_or_else(|e| panic!("{stem}: {e}"));
        let page = gallery_page(shot, b"font");
        assert!(
            !page.contains("<script") && !page.contains("<link"),
            "{stem}"
        );
        assert!(!page.contains("url(/"), "{stem}: an address in its page");
    }
    for h in model::hostile_texts() {
        for shot in shots(crate::REGISTRY, &Texts::Hostile(&h)) {
            let html = shot.html();
            model::render::check(&html).unwrap_or_else(|e| panic!("{}: {e}", shot.stem));
            assert!(
                !(h.contains('<') && html.contains(h.as_str())),
                "{}",
                shot.stem
            );
        }
    }
}

#[test]
fn an_asks_card_draws_each_field_as_what_it_is_and_every_argument_somewhere() {
    // The main view holds content, not a form: a schedule in words, a
    // file, a site, a quote; an internal value (an element's number, an
    // id, a reference) is only under "Exactly what will be done", where
    // every argument is, raw and whole.
    let all = gallery(crate::REGISTRY);
    let html = |stem: &str| all.iter().find(|s| s.stem == stem).unwrap().html();
    let main = |h: &str| h[..h.find("Exactly what").unwrap()].to_string();
    let weekly = html("schedule/ask-propose-weekly");
    let m = main(&weekly);
    assert!(
        m.contains("<b><bdi dir=auto>Weekend market list</bdi></b><small><bdi dir=auto>Every Friday at 07:30 · next Fri 25 Dec 07:30, Fri 1 Jan 07:30, Fri 8 Jan 07:30</bdi> · until 31 December 2026</small>"),
        "{m}"
    );
    for raw in ["fri", "2026-12-31", "UTC", "dl class=call"] {
        assert!(!m.contains(raw), "{raw} in {m}");
    }
    assert!(weekly.contains("2026-12-31") && weekly.contains(">Fri 07:30<"));
    // Several calendar lines read in words, with the next times over all
    // of them; a schedule's ask names no site, since a schedule starts on
    // a time and reads no page (specs/118, ADR 0112; specs/119 FR-022).
    let times = main(&html("schedule/ask-propose-times"));
    assert!(times.contains("Every day at 06:30; "), "{times}");
    assert!(!times.contains("town-pool"), "{times}");
    let upload = html("browser/ask-upload-file");
    let m = main(&upload);
    assert!(
        m.contains("bike-repair-quote.pdf") && m.contains("PDF · 182 KB"),
        "{m}"
    );
    assert!(!m.contains("f-3b9e21c4") && !m.contains(">7<"), "{m}");
    assert!(upload.contains("f-3b9e21c4"));
    assert!(!upload.contains("holds more than the summary"));
    let cancel = main(&html("schedule/ask-cancel-weekly"));
    assert!(
        cancel.contains("<small><bdi dir=auto>Every Friday at 07:30</bdi></small>")
            && !cancel.contains("5ca1ab1e"),
        "{cancel}"
    );
    // The decision is set apart; the standing rule is folded away.
    let feed = html("news/ask-add-feed");
    assert!(feed.contains("<div class=\"row decide\">"));
    assert!(feed.contains("<details data-k=rule><summary>Or decide for calls like it"));
    assert!(feed.contains(
        "Expires <time datetime=2026-01-15T11:00:00+01:00 data-at=2026-01-15T10:00:00Z \
data-zone=Europe/Oslo data-style=relative>in 1 hour</time>"
    ));
    // Every argument of every sample is on its card.
    for f in crate::REGISTRY {
        for a in f.offers.actions {
            let Does::Change(c) = &a.does else { continue };
            let Some(p) = c.ask.prompt() else { continue };
            for s in p.samples {
                let h = html(&format!("{}/ask-{}-{}", f.id, a.id, s.name));
                let args = (s.args)();
                for (k, v) in args.as_object().unwrap() {
                    // A list's items, a grid's cells and what an item
                    // of several parts holds, each on its own.
                    fn each_of(v: &Value, out: &mut Vec<Value>, depth: u8) {
                        match v {
                            Value::Array(xs) if depth < 2 => {
                                xs.iter().for_each(|x| each_of(x, out, depth + 1))
                            }
                            Value::Object(parts) if depth > 0 => {
                                parts.values().for_each(|x| each_of(x, out, depth))
                            }
                            one => out.push(one.clone()),
                        }
                    }
                    let mut each = vec![];
                    each_of(v, &mut each, 0);
                    for v in each {
                        // Text of several lines is drawn as a quote, its
                        // line breaks kept.
                        let (shown, quoted) = match &v {
                            Value::String(x) => (
                                model::words::escape(x, sesh_core::FieldKind::Other),
                                model::words::escape(x, sesh_core::FieldKind::Text),
                            ),
                            other => (other.to_string(), other.to_string()),
                        };
                        assert!(
                            h.contains(&shown) || h.contains(&quoted),
                            "{}.{}: {k} = {shown}",
                            f.id,
                            a.id
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn the_live_view_is_drawn_still_in_each_state_a_person_sees() {
    // The gallery has no stream: a live view's stills carry a fixed
    // picture (or none, while it waits) behind its empty image, and the
    // line the stream would say, in the stream's own words.
    let all = gallery(crate::REGISTRY);
    let shot = |stem: &str| all.iter().find(|s| s.stem == stem).unwrap();
    for (state, picture, mark, says) in [
        (
            "browser/live",
            true,
            "agent",
            "Live: <bdi dir=auto>Robin</bdi> is at work",
        ),
        (
            "browser/live-waiting",
            false,
            "agent",
            "Live: <bdi dir=auto>Robin</bdi> is at work",
        ),
        (
            "browser/live-taken-over",
            true,
            "you",
            "You have taken over",
        ),
        (
            "browser/live-closed",
            true,
            "closed",
            "The session is closed",
        ),
        ("browser/live-ended", true, "ended", "Live view ended"),
        // A session the person started again (specs/126 FR-015).
        ("browser/live-idle", true, "idle", "Live: nobody is driving"),
    ] {
        let s = shot(state);
        let html = s.html();
        assert!(
            html.contains("<div class=live><img id=live alt=\"\"><span id=pointer class=pointer hidden></span></div>"),
            "{state}"
        );
        assert!(
            html.contains(&format!(
                "<p id=result role=status data-state={mark}>{says}</p>"
            )),
            "{state}: {html}"
        );
        let page = gallery_page(s, b"font");
        assert_eq!(page.contains("image/svg+xml"), picture, "{state}");
    }
    // A live card has "Open" and "Stop", and nothing else to press.
    let live = shot("browser/live").html();
    assert_eq!(live.matches("<button").count(), 2, "{live}");
    assert!(
        live.contains("data-act=open>Open</button>")
            && live.contains("data-act=stop data-path=act class=alt>Stop</button>"),
        "{live}"
    );
    // An ended session's card (specs/126 FR-006 to FR-010): the same
    // frame, its kept picture, one line of the gateway's words with a
    // checked host name, the stream's own line empty, and "Start again"
    // only where there is somewhere to start it at.
    for (state, picture, says, again) in [
        (
            "browser/live-over",
            true,
            "Ended <time datetime=2026-01-15T09:42:00+01:00 data-at=2026-01-15T08:42:00Z \
             data-zone=Europe/Oslo data-style=datetime>today at 08:42 UTC</time> on library.example</span></p>",
            true,
        ),
        (
            "browser/live-over-stopped",
            true,
            "You stopped it <time datetime=2026-01-15T09:42:00+01:00 data-at=2026-01-15T08:42:00Z \
             data-zone=Europe/Oslo data-style=datetime>today at 08:42 UTC</time> on library.example</span></p>",
            true,
        ),
        (
            "browser/live-over-bare",
            false,
            "Ended <time datetime=2026-01-15T09:42:00+01:00 data-at=2026-01-15T08:42:00Z \
             data-zone=Europe/Oslo data-style=datetime>today at 08:42 UTC</time></span></p>",
            false,
        ),
    ] {
        let s = shot(state);
        let html = s.html();
        assert!(
            html.contains("<div class=live><img id=live alt=\"\"><span id=pointer class=pointer hidden></span></div><p id=result role=status></p><p class=state>"),
            "{state}: {html}"
        );
        assert!(html.contains(says), "{state}: {html}");
        assert_eq!(
            html.matches("<button").count(),
            usize::from(again),
            "{state}: {html}"
        );
        assert_eq!(
            html.contains(
                "data-act=again data-replace=/c/ data-path=act class=alt>Start again</button>"
            ),
            again,
            "{state}: {html}"
        );
        for no in ["https://", "http://", "data-state", "Open it to watch"] {
            assert!(!html.contains(no), "{state} has {no}: {html}");
        }
        let page = gallery_page(s, b"font");
        assert_eq!(page.contains("image/svg+xml"), picture, "{state}");
    }
    // The still is shapes only: no text, no address, nothing active.
    let still = sesh_gateway_core::sessions::STILL;
    for no in [
        "<text",
        "href",
        "<script",
        "<image",
        "url(",
        "<foreignObject",
    ] {
        assert!(!still.contains(no), "{no}");
    }
    // The stream says what the stills say, and marks the line with a
    // state from its own fixed set: never the message's string itself.
    let js = sesh_gateway_core::sessions::STREAM_JS;
    for w in [
        "'Live: ' + who + ' is at work'",
        "you: () => 'You have taken over'",
        "closed: () => 'The session is closed'",
        "idle: () => 'Live: nobody is driving'",
        "said('Live view ended', 'ended')",
        "said(m.error, 'error')",
        "Object.hasOwn(labels, m.state) ? m.state : null",
    ] {
        assert!(js.contains(w), "{w}");
    }
    assert!(
        !js.contains("dataset.state = m."),
        "a state from the message"
    );
}

#[test]
fn the_gallery_draws_the_same_pages_every_time() {
    // `make screenshots-check` draws twice and compares: nothing in a page
    // may vary (no clock, no random, no order of a map).
    let pages = |_: u8| -> Vec<(String, String)> {
        gallery(crate::REGISTRY)
            .iter()
            .map(|s| (s.stem.clone(), gallery_page(s, b"font")))
            .collect()
    };
    assert_eq!(pages(1), pages(2));
}

static WITH_OPENS: &[&Feature] = &[&sesh_feature_memory::MEMORY];

#[tokio::test]
async fn a_grant_opens_only_so_many_cards_and_each_says_which_grant_opened_it() {
    // specs/080 FR-004 (ADR 0077 d4); threat model F32. In the core this
    // called the kernel's own card methods; here it goes through the test
    // kit's card (`World::card`, `World::press`), which call the same.
    let w = world(WITH_OPENS, |_| {}).await;
    let note = w.card("ana", "memory", "note", None, None).await;
    for _ in 0..20 {
        match w.press(&note, "open", json!({})).await {
            Ok(Pressed::Opened(c)) => {
                assert_eq!((c.feature.as_str(), c.card.as_str()), ("memory", "memory"))
            }
            other => panic!("{other:?}"),
        }
    }
    let e = w.press(&note, "open", json!({})).await.unwrap_err();
    assert_eq!(e.status, 429);
    let opened: Vec<Option<String>> =
        w.db.admin_rows("SELECT opened_by FROM card_grants WHERE card = 'memory'")
            .await
            .iter()
            .map(|r| r.get(0))
            .collect();
    assert_eq!(opened.len(), 20, "none past the cap");
    assert!(opened.iter().all(|o| o.as_deref() == Some(note.grant())));
    // Another grant of the same card opens its own.
    let other = w.card("ana", "memory", "note", None, None).await;
    assert!(matches!(
        w.press(&other, "open", json!({})).await,
        Ok(Pressed::Opened(_))
    ));
    assert_eq!(OPENS_MAX, 20);
}

/// Every card in the gallery, as first drawn, fits one phone screen
/// (specs/101 FR-001): the committed pictures are what the cards
/// draw (`make screenshots-check`, CI's `card-screenshots`), so each
/// phone picture's height, at scale 2, is the card's. A picture of a
/// card with a fold open shows what the person opened to read, and
/// a fold is never open as a card is first drawn: it is left out.
#[test]
fn every_card_fits_one_phone_screen() {
    let opened: std::collections::HashSet<String> =
        sesh_gateway_core::cards::gallery(crate::REGISTRY)
            .iter()
            .filter(|s| s.html().contains(" open><summary>"))
            .map(|s| s.stem.clone())
            .collect();
    fn pngs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                pngs(&p, out);
            } else if p.to_string_lossy().contains("-mobile-") {
                out.push(p);
            }
        }
    }
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/screenshots/cards");
    let mut all = Vec::new();
    pngs(&root, &mut all);
    assert!(all.len() > 100, "{} pictures", all.len());
    let mut tall = Vec::new();
    for p in all {
        let name = p
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let stem = name.split("-mobile-").next().unwrap();
        if opened.contains(stem) {
            continue;
        }
        let b = std::fs::read(&p).unwrap();
        assert_eq!(&b[12..16], b"IHDR", "{}", p.display());
        let height = u32::from_be_bytes(b[20..24].try_into().unwrap()) / 2;
        if height > PHONE_HEIGHT {
            tall.push(format!("{name} {height}"));
        }
    }
    tall.sort();
    assert!(
        tall.is_empty(),
        "taller than a phone screen:\n{}",
        tall.join("\n")
    );
}
