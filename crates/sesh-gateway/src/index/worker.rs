//! Embedding what waits (specs/027 research.md R2, R10). An item is
//! searchable by its text as soon as it is put; this fills in the
//! vectors, in the background, one owner's passages per call. A passage
//! whose vector came from another model (the alias or the size changed,
//! or `sesh search rebuild` marked it) waits again.

use super::models;
use crate::Gateway;
use std::sync::Arc;
use std::time::Duration;

/// Passages read per round, and texts per call.
const ROUND: usize = 64;
const BATCH: usize = 16;

/// Embeds one round of waiting passages; how many got a vector.
pub async fn round(gw: &Gateway) -> Result<usize, String> {
    let Some(tag) = gw
        .settings
        .search
        .embed_tag()
        .filter(|_| models::embeds(gw))
    else {
        return Ok(0);
    };
    let waiting = gw.index.waiting(&tag, ROUND).await?;
    let mut done = 0;
    let mut owners: Vec<&str> = waiting.iter().map(|w| w.1.as_str()).collect();
    owners.dedup();
    owners.sort_unstable();
    owners.dedup();
    for owner in owners {
        let mine: Vec<&(i64, String, String)> = waiting.iter().filter(|w| w.1 == owner).collect();
        for batch in mine.chunks(BATCH) {
            let texts: Vec<String> = batch.iter().map(|w| w.2.clone()).collect();
            let Some(vectors) = models::embed_passages(gw, owner, &texts).await else {
                return Err("the embedding model didn't answer".into());
            };
            for (w, v) in batch.iter().zip(&vectors) {
                gw.index.set_vector(w.0, v, &tag).await?;
                done += 1;
            }
        }
    }
    Ok(done)
}

/// Runs rounds while there is work; then waits for a put, or a minute.
pub async fn run(gw: Arc<Gateway>) {
    loop {
        match round(&gw).await {
            Ok(n) if n > 0 => continue,
            Ok(_) => {
                let wait = tokio::time::sleep(Duration::from_secs(60));
                tokio::select! {
                    _ = gw.index.changed.notified() => {}
                    _ = wait => {}
                }
            }
            // The model or the store is down: try again in a while.
            Err(_) => tokio::time::sleep(Duration::from_secs(30)).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{NoModels, Options, Put};
    use crate::model::tests::gateway_with;
    use sesh_core::GatewaySettings;
    use sesh_core::util::Locked;

    fn settings(dimensions: Option<u32>, model: &str) -> GatewaySettings {
        let mut s = GatewaySettings::default();
        s.search.dimensions = dimensions;
        s.search.embed_model = model.into();
        s
    }

    async fn put(gw: &Gateway, owner: &str, r: &str, body: &str) {
        let p = Put {
            owner,
            kind: "note",
            r#ref: r,
            title: "",
            fields: serde_json::json!({}),
            body,
            ttl: None,
        };
        gw.index.put(&gw.settings.search, p, 1000).await.unwrap();
    }

    #[tokio::test]
    async fn waiting_passages_get_vectors_one_owner_per_call() {
        let (gw, r) = gateway_with(&["sesh-embed"], Some("sk-gw"), settings(Some(3), "e5")).await;
        for i in 0..20 {
            put(&gw, "ana", &format!("a{i}"), &format!("Ana's note {i}.")).await;
        }
        put(&gw, "ben", "b", "Ben's note.").await;
        assert_eq!(round(&gw).await.unwrap(), 21);
        assert_eq!(round(&gw).await.unwrap(), 0);
        let waiting: u64 = gw
            .index
            .status("e5/3")
            .await
            .unwrap()
            .iter()
            .map(|c| c.waiting)
            .sum();
        assert_eq!(waiting, 0);
        // Ana's twenty in two calls, Ben's one in his own: never together.
        let seen = r.seen.locked().clone();
        assert_eq!(seen.len(), 3);
        for (_, _, body) in &seen {
            let user = body["user"].as_str().unwrap();
            let texts = body["input"].to_string();
            assert_eq!(user.ends_with(":ben"), texts.contains("Ben"), "{user}");
            assert!(!(texts.contains("Ana") && texts.contains("Ben")));
        }
        // The vectors are found by meaning afterwards.
        struct Any;
        #[async_trait::async_trait]
        impl crate::index::Models for Any {
            async fn embed_query(&self, _: &str) -> Option<Vec<f32>> {
                Some(crate::index::normalise(vec![0.1, 0.2, 0.0]))
            }
            async fn rerank(&self, _: &str, _: &[String]) -> Option<Vec<f32>> {
                None
            }
        }
        let o = Options {
            kind: None,
            item: None,
            limit: 3,
            rerank: false,
            min_similarity: 0.5,
            margin: None,
            without: None,
        };
        let f = gw
            .index
            .search(&gw.settings.search, "ben", "zzz", &o, &Any, 1000)
            .await
            .unwrap();
        assert_eq!(f.hits.len(), 1);
        assert!(f.hits[0].matched.meaning);
        let _ = NoModels;
    }

    #[tokio::test]
    async fn a_changed_model_embeds_again_and_no_model_embeds_nothing() {
        let (gw, r) = gateway_with(&["sesh-embed"], Some("sk-gw"), settings(Some(3), "e5")).await;
        put(&gw, "ana", "a", "A note.").await;
        assert_eq!(round(&gw).await.unwrap(), 1);
        // Marked for a rebuild: embedded again.
        assert_eq!(gw.index.rebuild(None).await.unwrap(), 1);
        assert_eq!(round(&gw).await.unwrap(), 1);
        // Another model behind the alias: the same passage waits again.
        assert_eq!(gw.index.status("bge/3").await.unwrap()[0].waiting, 1);
        // The model is down: an error, and the passage still waits.
        gw.index.rebuild(None).await.unwrap();
        *r.status.locked() = 503;
        assert!(round(&gw).await.is_err());
        assert_eq!(gw.index.status("e5/3").await.unwrap()[0].waiting, 1);
        // No size set, or no alias: nothing is asked of anyone.
        for (aliases, dims) in [(&["sesh-embed"][..], None), (&["sesh-vision"][..], Some(3))] {
            let (gw, r) = gateway_with(aliases, Some("sk-gw"), settings(dims, "e5")).await;
            put(&gw, "ana", "a", "A note.").await;
            assert_eq!(round(&gw).await.unwrap(), 0);
            assert!(r.seen.locked().is_empty());
        }
    }
}
