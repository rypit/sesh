//! Which of a person's kept chats the chat app still holds (specs/122
//! FR-016, FR-017; ADR 0114): the core's one question to Open WebUI for
//! the feature that keeps past chats, asked as the transaction's owner
//! through the seam (`refs::Shelf::chat_held`). A chat counts as gone
//! only when the app says so while it accepts the person's key; any
//! other answer leaves it, and every chat not yet asked about, unknown.

use crate::cx::{Owner, Refusal};
use crate::data::Rows;
use crate::declare::{Feature, Words};
use crate::kernel::Kernel;

const NOT_KEEPING: Words = Words::new("Only the feature that keeps past chats may ask about them.");

/// What the chat app says of one kept chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// It is still there.
    Held,
    /// The app says it is gone (deleted, or not the person's).
    Gone,
    /// The app could not say: down, an odd answer, or no key.
    Unknown,
}

/// The core's handle for the feature that keeps past chats.
pub struct Chats<'a> {
    k: &'a Kernel,
    owner: &'a Owner,
    rows: Rows<'a>,
}

impl<'a> Chats<'a> {
    pub(crate) fn new(
        k: &'a Kernel,
        f: &'static Feature,
        owner: &'a Owner,
        rows: Rows<'a>,
    ) -> Result<Self, Refusal> {
        if !f.keeps.chats {
            return Err(Refusal::Invalid(NOT_KEEPING));
        }
        Ok(Chats { k, owner, rows })
    }

    /// For each of `ids`, whether the chat app still holds it, as the
    /// owner. The first answer that is neither held nor gone makes it and
    /// every id after it unknown: nothing is taken as gone on doubt.
    pub async fn held(&self, ids: &[String]) -> Vec<(String, Held)> {
        crate::cx::not_holding(&self.rows, "a call to the person's chat app");
        let shelf = self.k.seams.shelf.as_ref();
        let mut out = Vec::with_capacity(ids.len());
        let mut doubt = false;
        for id in ids {
            let held = if doubt {
                Held::Unknown
            } else {
                match shelf.chat_held(self.owner.as_str(), id).await {
                    Ok(true) => Held::Held,
                    Ok(false) => Held::Gone,
                    Err(_) => {
                        doubt = true;
                        Held::Unknown
                    }
                }
            };
            out.push((id.clone(), held));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cx::{Actor, Open};
    use crate::declare::Keeps;
    use crate::testing::probe::PROBE;
    use crate::testing::world::{World, world};

    static KEEP: Feature = Feature {
        id: "keep",
        about: &Words::new("Keeps chats, for the handle's tests."),
        keeps: Keeps {
            chats: true,
            ..Keeps::NONE
        },
        test_only: true,
        ..Feature::NONE
    };

    static REG: &[&Feature] = &[&KEEP, &PROBE];

    async fn ask(
        w: &World,
        f: &'static Feature,
        who: &str,
        ids: &[&str],
    ) -> Result<Vec<(String, Held)>, String> {
        let owner = Owner(who.into());
        let actor = Actor::Core {
            owner: owner.clone(),
        };
        let ids: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
        w.kernel
            .with_cx(Open::kept(f, &owner, &actor), move |cx| {
                Box::pin(async move {
                    let c = cx.chats()?;
                    Ok(c.held(&ids).await)
                })
            })
            .await
            .map_err(|e| format!("{e:?}"))
    }

    #[tokio::test]
    async fn the_chat_app_says_which_chats_it_holds_and_doubt_is_never_gone() {
        let w = world(REG, |_| {}).await;
        {
            let mut s = w.webui.lock().unwrap();
            s.new_chat("ana", "c-ana-1");
            s.new_chat("ana", "c-ana-2");
            s.new_chat("ben", "c-ben-1");
        }
        let got = ask(&w, &KEEP, "ana", &["c-ana-1", "c-ana-gone", "c-ben-1"])
            .await
            .unwrap();
        assert_eq!(
            got,
            vec![
                ("c-ana-1".into(), Held::Held),
                ("c-ana-gone".into(), Held::Gone),
                // Another person's chat is never held for ana.
                ("c-ben-1".into(), Held::Gone),
            ]
        );
        // The app down: nothing is gone.
        w.webui.lock().unwrap().chats_down = Some(500);
        let got = ask(&w, &KEEP, "ana", &["c-ana-1", "c-ana-gone"])
            .await
            .unwrap();
        assert!(got.iter().all(|(_, h)| *h == Held::Unknown), "{got:?}");
        w.webui.lock().unwrap().chats_down = None;
        // A person with no key: unknown.
        let got = ask(&w, &KEEP, "cara", &["c-x"]).await;
        assert!(
            got.map(|g| g.iter().all(|(_, h)| *h == Held::Unknown))
                .unwrap_or(true)
        );
    }

    #[tokio::test]
    async fn only_the_keeper_may_ask() {
        let w = world(REG, |_| {}).await;
        let got = ask(&w, &PROBE, "ana", &["c1"]).await;
        assert!(got.is_err(), "{got:?}");
    }
}
