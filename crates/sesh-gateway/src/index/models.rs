//! The models a search uses (specs/027 research.md R4, R11): reached only
//! on the gateway's model channel (specs/026), as purposes that return
//! numbers. A model that isn't configured, is down or answers the wrong
//! size is the same to a search: it goes without.

use super::Models;
use crate::Gateway;
use crate::model::{self, Content, Reply};

/// The channel's models, for one owner's search.
pub struct OnChannel<'a> {
    gw: &'a Gateway,
    owner: &'a str,
}

pub fn of<'a>(gw: &'a Gateway, owner: &'a str) -> OnChannel<'a> {
    OnChannel { gw, owner }
}

/// Whether passages can be embedded at all: a size is set and the
/// router serves the alias.
pub fn embeds(gw: &Gateway) -> bool {
    gw.settings.search.dimensions.is_some() && gw.channel.serves(model::EMBED.alias)
}

/// Vectors for `texts`, each with `prefix` before it, normalised; none
/// unless every one has the configured size.
async fn vectors(
    gw: &Gateway,
    purpose: &'static model::Purpose,
    owner: &str,
    prefix: &str,
    texts: &[String],
) -> Option<Vec<Vec<f32>>> {
    let size = gw.settings.search.dimensions? as usize;
    if !gw.channel.serves(purpose.alias) || texts.is_empty() {
        return None;
    }
    let sent: Vec<String> = texts.iter().map(|t| format!("{prefix}{t}")).collect();
    match model::call(gw, purpose, owner, Content::Texts(&sent)).await {
        Ok(Reply::Vectors(v)) if v.len() == texts.len() && v.iter().all(|x| x.len() == size) => {
            Some(v.into_iter().map(super::normalise).collect())
        }
        _ => None,
    }
}

/// A passage's vector while someone waits (a fact being remembered).
pub async fn embed_now(gw: &Gateway, owner: &str, text: &str) -> Option<Vec<f32>> {
    let prefix = &gw.settings.search.passage_prefix;
    vectors(gw, &model::EMBED_QUERY, owner, prefix, &[text.to_string()])
        .await?
        .pop()
}

/// One owner's passages' vectors, in the background: it waits while a
/// chat turn is in progress.
pub async fn embed_passages(gw: &Gateway, owner: &str, texts: &[String]) -> Option<Vec<Vec<f32>>> {
    let prefix = &gw.settings.search.passage_prefix;
    vectors(gw, &model::EMBED, owner, prefix, texts).await
}

#[async_trait::async_trait]
impl Models for OnChannel<'_> {
    async fn embed_query(&self, text: &str) -> Option<Vec<f32>> {
        let prefix = &self.gw.settings.search.query_prefix;
        vectors(
            self.gw,
            &model::EMBED_QUERY,
            self.owner,
            prefix,
            &[text.to_string()],
        )
        .await?
        .pop()
    }

    async fn rerank(&self, query: &str, passages: &[String]) -> Option<Vec<f32>> {
        if !self.gw.channel.serves(model::RERANK.alias) {
            return None;
        }
        let content = Content::Rank { query, passages };
        match model::call(self.gw, &model::RERANK, self.owner, content).await {
            Ok(Reply::Scores(s)) if s.len() == passages.len() => {
                Some(s.into_iter().map(|x| x as f32).collect())
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::gateway_with;
    use sesh_core::GatewaySettings;
    use sesh_core::util::Locked;

    fn settings(dimensions: Option<u32>) -> GatewaySettings {
        let mut s = GatewaySettings::default();
        s.search.dimensions = dimensions;
        s.search.query_prefix = "query: ".into();
        s.search.passage_prefix = "passage: ".into();
        s
    }

    const BOTH: &[&str] = &["sesh-embed", "sesh-rerank"];

    #[tokio::test]
    async fn vectors_and_scores_come_over_the_channel_with_the_configured_prefixes() {
        // The fake router answers three numbers per text.
        let (gw, r) = gateway_with(BOTH, Some("sk-gw"), settings(Some(3))).await;
        assert!(embeds(&gw));
        let q = of(&gw, "ana").embed_query("timing belt").await.unwrap();
        assert_eq!(q.len(), 3);
        assert!(
            (super::super::cosine(&q, &q) - 1.0).abs() < 1e-5,
            "normalised"
        );
        let texts = vec!["one".to_string(), "two".to_string()];
        assert_eq!(embed_passages(&gw, "ana", &texts).await.unwrap().len(), 2);
        assert!(embed_now(&gw, "ana", "a fact").await.is_some());
        let s = of(&gw, "ana").rerank("q", &texts).await.unwrap();
        // In the order the passages were given, whatever order came back.
        assert_eq!(s, vec![0.1, 0.9]);
        let seen = r.seen.locked().clone();
        assert_eq!(
            seen[0].2["input"],
            serde_json::json!(["query: timing belt"])
        );
        assert_eq!(
            seen[1].2["input"],
            serde_json::json!(["passage: one", "passage: two"])
        );
        assert_eq!(seen[2].2["input"], serde_json::json!(["passage: a fact"]));
        assert_eq!(seen[3].0, "/v1/rerank");
        // Each call is one audit row with no content, under its purpose.
        let e = gw.audit.entries();
        let names: Vec<_> = e.iter().filter_map(|x| x.method.clone()).collect();
        assert_eq!(names, ["embed-query", "embed", "embed-query", "rerank"]);
        let all = format!("{e:?}");
        assert!(!all.contains("timing") && !all.contains("a fact"), "{all}");
    }

    #[tokio::test]
    async fn a_missing_model_or_a_wrong_size_is_gone_without_a_call() {
        // No size set: nothing is embedded, and nothing is asked.
        let (gw, r) = gateway_with(BOTH, Some("sk-gw"), settings(None)).await;
        assert!(!embeds(&gw));
        assert!(of(&gw, "ana").embed_query("x").await.is_none());
        assert!(r.seen.locked().is_empty());
        // The alias isn't served: no call, no audit row of a failure.
        let (gw, r) = gateway_with(&["sesh-vision"], Some("sk-gw"), settings(Some(3))).await;
        assert!(!embeds(&gw));
        assert!(of(&gw, "ana").embed_query("x").await.is_none());
        assert!(
            of(&gw, "ana")
                .rerank("q", &["p".to_string()])
                .await
                .is_none()
        );
        assert!(r.seen.locked().is_empty() && gw.audit.entries().is_empty());
        // The model answers another size than the setting: not used.
        let (gw, _) = gateway_with(BOTH, Some("sk-gw"), settings(Some(384))).await;
        assert!(of(&gw, "ana").embed_query("x").await.is_none());
        // The router is down: the search goes without.
        let (gw, r) = gateway_with(BOTH, Some("sk-gw"), settings(Some(3))).await;
        *r.status.locked() = 503;
        assert!(of(&gw, "ana").embed_query("x").await.is_none());
        assert!(
            of(&gw, "ana")
                .rerank("q", &["p".to_string()])
                .await
                .is_none()
        );
    }
}
