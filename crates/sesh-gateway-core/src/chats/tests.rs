//! specs/123 T012: the core keeps the chats in the person's folder.

use super::parts::{Message, Who};
use super::*;
use crate::declare::{Keeps, Place};
use crate::testing::probe::PROBE;
use crate::testing::world::{A1, B1, World, world};

/// What the keeper's place was told, by owner, in order.
static TOLD: std::sync::Mutex<Vec<(String, Vec<String>)>> = std::sync::Mutex::new(vec![]);

fn told<'a>(
    cx: &'a mut crate::cx::Cx<'_>,
    paths: Vec<String>,
) -> futures_util::future::BoxFuture<'a, Result<(), Refusal>> {
    let owner = cx.owner.0.clone();
    Box::pin(async move {
        TOLD.lock().unwrap().push((owner, paths));
        Ok(())
    })
}

static KEEP: Feature = Feature {
    id: "keep",
    about: &Words::new("Keeps chats, for the core's chat tests."),
    keeps: Keeps {
        chats: true,
        folder: &[Place {
            at: ROOT,
            label: Words::new("Past chats"),
            edit: None,
            card: None,
            changed: Some(told),
        }],
        ..Keeps::NONE
    },
    test_only: true,
    ..Feature::NONE
};

static REG: &[&Feature] = &[&KEEP, &PROBE];

async fn w() -> World {
    world(REG, |_| {}).await
}

fn ana() -> Owner {
    Owner("ana".into())
}

fn said(who: Who, text: &str) -> Message {
    Message {
        who,
        at: String::new(),
        text: text.into(),
        marks: vec![],
    }
}

#[test]
fn a_chats_id_is_twelve_lowercase_base32() {
    let a = new_id();
    assert_eq!(a.len(), 12);
    assert!(
        a.bytes()
            .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b)),
        "{a}"
    );
    assert_ne!(a, new_id());
}

#[test]
fn a_headings_time_is_read_by_its_own_offset() {
    // specs/124: a heading carries its offset (and its zone's name when it
    // isn't the chat's), so it reads as one moment whatever zone the
    // person is in now; a header's time is RFC 9557.
    let ny = "America/New_York";
    assert_eq!(
        moment("2026-12-25 09:14 -05:00", ny),
        "2026-12-25T09:14:00-05:00[America/New_York]"
    );
    assert_eq!(
        moment("2026-12-25 14:14 +00:00 Europe/Lisbon", ny),
        "2026-12-25T14:14:00+00:00[Europe/Lisbon]"
    );
    assert_eq!(
        moment("2026-12-25T09:14:00-05:00[America/New_York]", "UTC"),
        "2026-12-25T09:14:00-05:00[America/New_York]"
    );
    // The hour a clock goes back: two headings, two moments an hour apart.
    let a = at_of("2026-11-01 01:30 -04:00", ny).unwrap();
    let b = at_of("2026-11-01 01:30 -05:00", ny).unwrap();
    assert_eq!(b.secs() - a.secs(), 3600);
    // A heading with no offset isn't a time sesh wrote.
    assert_eq!(moment("2026-12-25 09:14", ny), "");
    assert_eq!(moment("not a time", ny), "");
}

#[tokio::test]
async fn a_chat_is_made_written_and_read_back_in_spec_122s_form() {
    let w = w().await;
    let k = &w.kernel;
    let a1 = AgentId(A1.into());
    let c = k.new_chat(&ana(), &a1, false).await.unwrap();
    assert_eq!(c.id.len(), 12);
    assert!(c.dir.starts_with("chats/2027/01/2027-01-15-"), "{}", c.dir);
    k.chat_add(
        &ana(),
        &c.id,
        vec![said(Who::Person, "What should I pack for Lisbon?")],
        None,
    )
    .await
    .unwrap();
    let n = k
        .chat_add(
            &ana(),
            &c.id,
            vec![said(Who::Agent("Robin".into()), "A rain jacket.")],
            Some(RunId(7)),
        )
        .await
        .unwrap();
    assert_eq!(n, 2);
    let (info, msgs) = k.open_chat(&ana(), &c.id).await.unwrap().unwrap();
    assert_eq!(
        info.name, "What should I pack for Lisbon?",
        "named from its first words"
    );
    assert_eq!(info.agent, A1);
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[1].text, "A rain jacket.");
    assert_eq!(msgs[1].at, "2027-01-15 08:00 +00:00");
    assert_eq!(k.chat_runs(&ana(), &c.id).await, vec![(2, RunId(7))]);
    // On disk, as spec 122 writes it, in the person's own folder.
    let file =
        std::fs::read_to_string(w.folder_of("ana").join(format!("{}001.md", c.dir))).unwrap();
    assert!(
        file.contains("name: What should I pack for Lisbon?"),
        "{file}"
    );
    assert!(
        file.contains("## You · 2027-01-15 08:00 +00:00\nWhat should I pack for Lisbon?"),
        "{file}"
    );
    // The keeper's place was told of each change, so search follows.
    assert!(
        TOLD.lock()
            .unwrap()
            .iter()
            .any(|(o, p)| o == "ana" && p.iter().any(|p| p.starts_with(&c.dir)))
    );
}

#[tokio::test]
async fn a_chat_kept_while_travelling_keeps_each_moment() {
    // specs/124 User Story 1: a chat begun in New York and carried on in
    // Lisbon names New York's zone once and each heading its offset; after
    // the zone changes again, every moment reads the same.
    let w = w().await;
    let k = &w.kernel;
    let a1 = AgentId(A1.into());
    let zone = |z: &'static str| async move {
        k.in_tx(&ana(), move |rows| {
            Box::pin(async move {
                crate::whereabouts::set_zone(&rows, z, crate::whereabouts::From::Page, 0).await
            })
        })
        .await
        .unwrap()
    };
    assert!(zone("America/New_York").await);
    let c = k.new_chat(&ana(), &a1, false).await.unwrap();
    k.chat_add(&ana(), &c.id, vec![said(Who::Person, "Packing")], None)
        .await
        .unwrap();
    assert!(zone("Europe/Lisbon").await);
    k.chat_add(&ana(), &c.id, vec![said(Who::Person, "Landed")], None)
        .await
        .unwrap();
    let (info, before) = k.open_chat(&ana(), &c.id).await.unwrap().unwrap();
    assert_eq!(info.zone, "America/New_York");
    // 2027-01-15 08:00 UTC: 03:00 in New York, the day it began there.
    assert!(c.dir.starts_with("chats/2027/01/2027-01-15-"), "{}", c.dir);
    assert_eq!(before[0].at, "2027-01-15 03:00 -05:00");
    assert_eq!(before[1].at, "2027-01-15 08:00 +00:00 Europe/Lisbon");
    let file =
        std::fs::read_to_string(w.folder_of("ana").join(format!("{}001.md", c.dir))).unwrap();
    assert!(file.contains("zone: America/New_York\n"), "{file}");
    assert!(
        file.contains("started: 2027-01-15T03:00:00-05:00[America/New_York]"),
        "{file}"
    );
    assert!(zone("Asia/Tokyo").await);
    let (_, after) = k.open_chat(&ana(), &c.id).await.unwrap().unwrap();
    for (b, a) in before.iter().zip(&after) {
        assert_eq!(b.at, a.at);
        assert_eq!(
            at_of(&a.at, &info.zone).unwrap().secs(),
            1_800_000_000,
            "both were written at the test clock's 08:00 UTC"
        );
    }
}

#[tokio::test]
async fn chats_list_main_first_then_newest_and_only_the_owners() {
    let w = w().await;
    let k = &w.kernel;
    let a1 = AgentId(A1.into());
    let first = k.new_chat(&ana(), &a1, false).await.unwrap();
    w.clock.set(crate::testing::world::START + 3600);
    let second = k.new_chat(&ana(), &a1, false).await.unwrap();
    k.chat_add(&ana(), &second.id, vec![said(Who::Person, "hi")], None)
        .await
        .unwrap();
    let main = k.main_chat(&ana(), &a1).await.unwrap();
    assert!(main.main);
    assert_eq!(
        k.main_chat(&ana(), &a1).await.unwrap().id,
        main.id,
        "one main chat an agent"
    );
    let ids: Vec<String> = k
        .chats(&ana())
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(
        ids,
        vec![main.id.clone(), second.id.clone(), first.id.clone()]
    );
    // Ben has none, and can't open, name, add to or delete ana's.
    let ben = Owner("ben".into());
    assert!(k.chats(&ben).await.unwrap().is_empty());
    assert!(k.open_chat(&ben, &first.id).await.unwrap().is_none());
    assert!(k.rename_chat(&ben, &first.id, "mine").await.is_err());
    assert!(k.delete_chat(&ben, &first.id).await.is_err());
    assert!(
        k.chat_add(&ben, &first.id, vec![said(Who::Person, "x")], None)
            .await
            .is_err()
    );
    // Nor make one with ana's agent.
    assert!(matches!(
        k.new_chat(&ben, &a1, false).await,
        Err(Refusal::NotFound)
    ));
    assert!(k.new_chat(&ben, &AgentId(B1.into()), false).await.is_ok());
}

#[tokio::test]
async fn a_rename_changes_only_the_name_and_a_delete_is_one_change_as_the_persons() {
    let w = w().await;
    let k = &w.kernel;
    let a1 = AgentId(A1.into());
    let c = k.new_chat(&ana(), &a1, false).await.unwrap();
    k.chat_add(&ana(), &c.id, vec![said(Who::Person, "first words")], None)
        .await
        .unwrap();
    k.rename_chat(&ana(), &c.id, "Tap repair\nquote")
        .await
        .unwrap();
    let (info, msgs) = k.open_chat(&ana(), &c.id).await.unwrap().unwrap();
    assert_eq!(info.name, "Tap repair quote");
    assert_eq!(msgs.len(), 1);
    k.delete_chat(&ana(), &c.id).await.unwrap();
    assert!(k.open_chat(&ana(), &c.id).await.unwrap().is_none());
    assert!(!w.folder_of("ana").join(&c.dir).join("001.md").exists());
    let origins =
        w.db.admin_rows("SELECT origin FROM folder_changes ORDER BY id DESC LIMIT 1")
            .await;
    assert_eq!(origins[0].get::<_, String>("origin"), "person");
    // A main chat stays.
    let main = k.main_chat(&ana(), &a1).await.unwrap();
    assert!(matches!(
        k.delete_chat(&ana(), &main.id).await,
        Err(Refusal::Conflict(_))
    ));
}

#[tokio::test]
async fn a_new_chat_is_named_from_its_first_words_and_found_by_its_words_alone() {
    // T034: a name from the first message, no model asked (FR-024); a
    // search through the owner's own chats; a delete tells the keeper,
    // so its index drops the chat.
    let w = w().await;
    let k = &w.kernel;
    let a1 = AgentId(A1.into());
    let c = k.new_chat(&ana(), &a1, false).await.unwrap();
    let long = "Could you find a plumber who can come out this week to fix the dripping kitchen tap please";
    k.chat_add(&ana(), &c.id, vec![said(Who::Person, long)], None)
        .await
        .unwrap();
    let (info, _) = k.open_chat(&ana(), &c.id).await.unwrap().unwrap();
    assert!(info.name.chars().count() <= 60, "{}", info.name);
    assert!(long.starts_with(&info.name), "{}", info.name);
    assert!(!info.name.ends_with(' '));
    // A later message doesn't rename it.
    k.chat_add(&ana(), &c.id, vec![said(Who::Person, "and the bath")], None)
        .await
        .unwrap();
    let (again, _) = k.open_chat(&ana(), &c.id).await.unwrap().unwrap();
    assert_eq!(again.name, info.name);
    // Ben's chat with the same words is not ana's to find.
    let ben = Owner("ben".into());
    let bc = k.new_chat(&ben, &AgentId(B1.into()), false).await.unwrap();
    k.chat_add(
        &ben,
        &bc.id,
        vec![said(Who::Person, "a DRIPPING tap")],
        None,
    )
    .await
    .unwrap();
    assert_eq!(k.chats_with(&ana(), "dripping").await, vec![c.id.clone()]);
    assert_eq!(k.chats_with(&ben, "dripping").await, vec![bc.id.clone()]);
    assert!(k.chats_with(&ana(), "nothing like it").await.is_empty());
    let of_it = || {
        TOLD.lock()
            .unwrap()
            .iter()
            .filter(|(o, p)| o == "ana" && p.iter().any(|p| p.starts_with(&c.dir)))
            .count()
    };
    let before = of_it();
    k.delete_chat(&ana(), &c.id).await.unwrap();
    assert_eq!(of_it(), before + 1, "the keeper is told of the delete");
    assert!(k.chats_with(&ana(), "dripping").await.is_empty());
}
