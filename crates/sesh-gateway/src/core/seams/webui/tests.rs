//! The Open WebUI seam against its small fake (L-RUN-013, L-RUN-014,
//! L-ISO-076, L-SEC-046, L-EGR-051).

use super::fake::{self, St};
use super::*;
use crate::core::cx::{AgentId, Owner};
use crate::core::refs::{Shelf, ShelfError};

fn post(owner: &str, chat: Option<&str>, text: &str) -> Post {
    Post {
        owner: Owner(owner.into()),
        agent: AgentId("a1".into()),
        chat: chat.map(str::to_string),
        text: text.into(),
        effects: vec![],
        embeds: vec!["http://cards/c/probe/items/g1#s3cret".into()],
        files: vec![],
        title: "Robin".into(),
    }
}

async fn setup() -> (St, Webui) {
    let st = St::default();
    {
        let mut s = st.lock().unwrap();
        s.keys.insert("ck-ana".into(), "ana".into());
        s.keys.insert("ck-ben".into(), "ben".into());
        s.new_chat("ana", "ana-chat");
        s.new_chat("ben", "ben-chat");
    }
    let base = fake::serve(st.clone()).await;
    let keys = Arc::new(Keys::fixed(&[], &[("ana", "ck-ana"), ("ben", "ck-ben")]));
    (st, Webui::new(&base, keys))
}

#[tokio::test]
async fn a_post_goes_into_the_owners_own_chat_linked_to_its_parent_with_its_cards_beside_the_text()
{
    // L-RUN-013, L-SEC-046, L-ISO-076
    let (st, w) = setup().await;
    let to = w
        .post(&post("ana", Some("ana-chat"), "Done."))
        .await
        .unwrap();
    assert_eq!(to.chat, "ana-chat");
    {
        let s = st.lock().unwrap();
        assert_eq!(
            s.thread("ana-chat"),
            vec![
                ("user".into(), "hello".into()),
                ("assistant".into(), "Done.".into())
            ]
        );
        let m = s.last("ana-chat");
        assert_eq!(m["embeds"][0], "http://cards/c/probe/items/g1#s3cret");
        assert!(!m["content"].as_str().unwrap().contains("http"));
        assert_eq!(m["model"], "a1");
    }
    // Another person's chat is no chat of ana's: Gone, nothing written.
    assert_eq!(
        w.post(&post("ana", Some("ben-chat"), "x")).await,
        Err(PostFailed::Gone)
    );
    assert_eq!(st.lock().unwrap().thread("ben-chat").len(), 1);
    assert_eq!(
        w.post(&post("ana", Some("no-such"), "x")).await,
        Err(PostFailed::Gone)
    );
}

#[tokio::test]
async fn no_chat_makes_one_in_the_keys_own_account_and_pins_it_once() {
    // L-RUN-013, L-ISO-073 (made in the owner's account)
    let (st, w) = setup().await;
    let to = w.post(&post("ben", None, "Hi.")).await.unwrap();
    let s = st.lock().unwrap();
    let c = &s.chats[&to.chat];
    assert_eq!(c.user, "ben");
    assert_eq!(c.title, "Robin");
    assert!(c.pinned);
    assert_eq!(s.pins, 1);
}

#[tokio::test]
async fn a_message_the_person_writes_meanwhile_is_kept_and_ours_follows_it() {
    // L-RUN-014
    let (st, w) = setup().await;
    st.lock().unwrap().person_next = Some(("ana-chat".into(), "wait".into()));
    w.post(&post("ana", Some("ana-chat"), "Result."))
        .await
        .unwrap();
    let s = st.lock().unwrap();
    assert_eq!(
        s.thread("ana-chat"),
        vec![
            ("user".into(), "hello".into()),
            ("user".into(), "wait".into()),
            ("assistant".into(), "Result.".into())
        ]
    );
}

#[tokio::test]
async fn a_refused_key_or_none_is_key_refused_and_down_is_down() {
    // L-RUN-013, L-RUN-015 (what the core waits on)
    let (st, w) = setup().await;
    st.lock().unwrap().keys.remove("ck-ana");
    assert_eq!(
        w.post(&post("ana", Some("ana-chat"), "x")).await,
        Err(PostFailed::KeyRefused)
    );
    assert_eq!(
        w.post(&post("zed", None, "x")).await,
        Err(PostFailed::KeyRefused)
    );
    let down = Webui::new(
        "http://127.0.0.1:9",
        Arc::new(Keys::fixed(&[], &[("ana", "k")])),
    );
    assert_eq!(
        down.post(&post("ana", Some("ana-chat"), "x")).await,
        Err(PostFailed::Down)
    );
}

#[tokio::test]
async fn a_reply_over_the_limit_is_refused_unparsed() {
    // L-EGR-051 (Open WebUI's replies)
    let (_st, w) = setup().await;
    let w = w.with_reply_limit(10);
    assert_eq!(
        w.post(&post("ana", Some("ana-chat"), "x")).await,
        Err(PostFailed::Down)
    );
}

#[test]
fn ids_have_open_webuis_shape() {
    // L-OTH-027 (the ids the gateway makes)
    let a = new_message_id();
    assert_eq!(a.len(), 36);
    assert_eq!(a.matches('-').count(), 4);
    assert_ne!(a, new_message_id());
}

#[tokio::test]
async fn a_persons_files_are_reached_only_as_them_and_only_by_a_uuid() {
    // L-ISO-032 (files, bytes and text only as their owner; a bad key is
    // a refused key, not a missing file; bytes over the limit refused, not
    // cut), L-EGR-053 (only a UUID goes into a path), L-UNT-025 (a
    // chat's files by id only)
    let (st, w) = setup().await;
    let (mine, bens) = {
        let mut s = st.lock().unwrap();
        let mine = s.upload("ana", "a.txt", "text/plain", b"hello ana", "hello ana");
        let bens = s.upload("ben", "b.txt", "text/plain", b"hello ben", "hello ben");
        s.person_sends("ana-chat", "here", &[&mine, &bens], Some("claimed.exe"));
        (mine, bens)
    };
    let listed = w.list("ana").await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (
            listed[0].name.as_str(),
            listed[0].mime.as_str(),
            listed[0].size
        ),
        ("a.txt", "text/plain", 9)
    );
    assert_eq!(
        w.find("ana", &bens).await,
        Ok(None),
        "another's reads as none"
    );
    assert_eq!(w.bytes("ana", &bens, 100).await, Err(ShelfError::Gone));
    assert_eq!(w.delete("ana", &bens).await, Ok(()));
    assert!(st.lock().unwrap().files.contains_key(&bens), "his stays");
    assert_eq!(w.bytes("ana", &mine, 100).await.unwrap(), b"hello ana");
    assert_eq!(w.bytes("ana", &mine, 4).await, Err(ShelfError::TooLarge));
    // A chat's files: ids only, each the chat's; ben can't read her chat.
    let ids = w.in_chat("ana", "ana-chat").await.unwrap();
    assert_eq!(ids, [(mine.clone(), true), (bens.clone(), true)]);
    assert!(w.in_chat("ben", "ana-chat").await.is_err());
    // Nothing that isn't a UUID reaches a path.
    let before = st.lock().unwrap().file_calls.len();
    for bad in [
        "../chats/ana-chat",
        "x",
        "00000000-0000-4000-8000-00000000000g",
    ] {
        assert_eq!(w.find("ana", bad).await, Ok(None));
        assert_eq!(w.bytes("ana", bad, 10).await, Err(ShelfError::Gone));
        assert_eq!(w.delete("ana", bad).await, Ok(()));
    }
    assert_eq!(st.lock().unwrap().file_calls.len(), before);
    // A refused key is a refused key; a person with none, likewise.
    st.lock().unwrap().keys.remove("ck-ana");
    assert_eq!(w.find("ana", &mine).await, Err(ShelfError::NoKey));
    assert_eq!(w.list("ana").await, Err(ShelfError::NoKey));
    assert_eq!(w.list("zed").await, Err(ShelfError::NoKey));
    // An upload is the person's, with the exact bytes.
    let w2 = Webui::new(
        &fake::serve(st.clone()).await,
        Arc::new(Keys::fixed(&[], &[("ben", "ck-ben")])),
    );
    let up = w2
        .put("ben", "n.csv", "text/csv", b"a,b\n".to_vec())
        .await
        .unwrap();
    let s = st.lock().unwrap();
    let f = &s.files[&up.id];
    assert_eq!(
        (f.user.as_str(), f.bytes.as_slice(), f.processed),
        ("ben", b"a,b\n".as_slice(), false)
    );
    // No file's text is ever asked for (specs/106 SC-002).
    assert!(
        !s.file_calls.iter().any(|(c, _)| c.contains("data/content")),
        "{:?}",
        s.file_calls
    );
}

#[tokio::test]
async fn a_chats_name_is_read_with_the_persons_own_key() {
    // specs/108 FR-071: the name Open WebUI holds for the chat, asked as
    // its person; and whether the chat has a reply yet.
    use crate::core::topics::{ChatNames, NameError, Named};
    let (st, w) = setup().await;
    st.lock()
        .unwrap()
        .named_chat("ana", "named", "Rentals in Ohio");
    assert_eq!(
        w.named("ana", "named").await,
        Ok(Named {
            title: "Rentals in Ohio".into(),
            replied: true
        })
    );
    // A chat with only the person's message, and one whose reply is
    // still empty, have no reply.
    assert_eq!(
        w.named("ana", "ana-chat").await,
        Ok(Named {
            title: "chat".into(),
            replied: false
        })
    );
    {
        let mut s = st.lock().unwrap();
        let c = s.chats.get_mut("ana-chat").unwrap();
        c.messages.insert(
            "m1".into(),
            serde_json::json!({"id": "m1", "parentId": "m0", "childrenIds": [], "role": "assistant", "content": ""}),
        );
    }
    assert!(!w.named("ana", "ana-chat").await.unwrap().replied);
    // A long name is read to a bound.
    st.lock().unwrap().rename("named", &"x".repeat(5000));
    assert_eq!(w.named("ana", "named").await.unwrap().title.len(), 300);
    // Another person's chat, a chat that never was and an id that is no
    // id read as gone: nothing of them is returned.
    assert_eq!(w.named("ana", "ben-chat").await, Err(NameError::Gone));
    assert_eq!(w.named("ana", "no-such").await, Err(NameError::Gone));
    assert_eq!(w.named("ana", "../ben-chat").await, Err(NameError::Gone));
    // A refused key, or no key at all, is not a missing chat.
    st.lock().unwrap().keys.remove("ck-ana");
    assert_eq!(w.named("ana", "named").await, Err(NameError::Unreadable));
    assert_eq!(w.named("cy", "named").await, Err(NameError::Unreadable));
}
