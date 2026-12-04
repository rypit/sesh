//! The Open WebUI seam against its small fake (L-RUN-013, L-RUN-014,
//! L-ISO-076, L-SEC-046, L-EGR-051).

use super::fake::{self, St};
use super::*;
use crate::core::cx::{AgentId, Owner};

fn post(owner: &str, chat: Option<&str>, text: &str) -> Post {
    Post {
        owner: Owner(owner.into()),
        agent: AgentId("a1".into()),
        chat: chat.map(str::to_string),
        text: text.into(),
        effects: vec![],
        embeds: vec!["http://cards/c/probe/items/g1#s3cret".into()],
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
