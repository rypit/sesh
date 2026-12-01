//! The models a search uses (specs/027 research.md R4, R11): reached only
//! on the gateway's model channel (specs/026), as purposes that return
//! numbers.

use super::Models;
use crate::Gateway;

/// The channel's models, for one owner's search.
pub struct OnChannel<'a> {
    #[allow(dead_code)]
    gw: &'a Gateway,
    #[allow(dead_code)]
    owner: &'a str,
}

pub fn of<'a>(gw: &'a Gateway, owner: &'a str) -> OnChannel<'a> {
    OnChannel { gw, owner }
}

#[async_trait::async_trait]
impl Models for OnChannel<'_> {
    async fn embed_query(&self, _text: &str) -> Option<Vec<f32>> {
        None
    }

    async fn rerank(&self, _query: &str, _passages: &[String]) -> Option<Vec<f32>> {
        None
    }
}
