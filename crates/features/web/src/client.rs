//! web's seam (constitution VIII; ADR 0043 d9): the one module that
//! reaches SearXNG, through the core's `cx.outside` only. It asks the
//! search service's JSON API and maps its results; the reply is read
//! whole under its limit by the core, never cut.

use serde_json::{Value, json};
use sesh_gateway_core::cx::{Cx, Refusal};
use sesh_gateway_core::declare::{Hosts, Outside, Words};
use sesh_gateway_core::outside::Req;

/// SearXNG, on the gateway's `search` network unless the operator puts it
/// elsewhere (a test stack's fakes).
pub const SEARXNG: Outside = Outside {
    component: "searxng",
    hosts: Hosts::At("http://searxng:8080"),
    reply_max: 2 << 20,
    secs: 15,
    gap_ms: 0,
    tools: &[],
    services: &[],
};

const FAILED: Words = Words::new("The search service answered with an error; nothing was found.");
const UNREADABLE: Words = Words::new("The search service sent results that could not be read.");

/// The first `limit` results for `query`.
pub async fn search(cx: &Cx<'_>, query: &str, limit: usize) -> Result<Value, Refusal> {
    let r = cx
        .outside
        .call(
            SEARXNG.component,
            "/search",
            &[("q", query), ("format", "json")],
            Req::default(),
        )
        .await?;
    if !r.success() {
        return Err(Refusal::Outside(FAILED));
    }
    let body = r.json().ok_or(Refusal::Outside(UNREADABLE))?;
    Ok(results(&body, limit))
}

/// SearXNG's results as the agent gets them: title, address and snippet,
/// at most `limit`; anything else it sent is left out.
pub fn results(body: &Value, limit: usize) -> Value {
    let text = |r: &Value, k: &str| r[k].as_str().unwrap_or("").to_string();
    Value::Array(
        body["results"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .take(limit)
            .map(|r| {
                json!({
                    "title": text(r, "title"),
                    "url": text(r, "url"),
                    "snippet": text(r, "content"),
                })
            })
            .collect(),
    )
}
