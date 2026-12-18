//! One HTTPS request with the person's grant (specs/043 FR-001; ADR 0046
//! d4; constitution II, III): `cx.rest` is `cx.mcp`'s sibling, for a
//! service that has no MCP server for what a feature must do.
//!
//! - The feature names a service it declares at one address, a method,
//!   a path under that address, a query and an optional JSON body. The
//!   core gets the token and puts it on the request: a feature never
//!   holds one.
//! - A 401 drops the token in memory, so the next call gets another.
//!   401, 403, 429 and a 5xx are refusals in the core's fixed words:
//!   nothing of the service's text is used. Any other reply is the
//!   feature's to read, under the service's declared limit.

use super::cx::{Cx, Refusal};
use super::declare::Words;
use super::outside::{Method, Reply, Req};
use crate::core::cards::model::words::Slot;
use serde_json::Value;

const NO_ACCESS: &str = "{} did not accept sesh's access. Try again; if it goes on, the person disconnects and connects again.";
const FORBIDDEN: &str = "{} says this isn't permitted for the person's grant or client.";
const BUSY: &str = "{} says too much was asked of it for now. Try again later.";
const FAILED: &str = "{} could not do that; nothing was done.";

/// One request: what it is besides the service it goes to.
pub struct Rest<'b> {
    pub method: Method,
    /// From `/`, under the service's address.
    pub path: &'b str,
    /// Encoded by the core: a value can't become another parameter.
    pub query: &'b [(&'b str, &'b str)],
    pub json: Option<&'b Value>,
}

impl Cx<'_> {
    /// Sends `req` to `component`, a service this feature declares at one
    /// address, with the person's grant. `Refusal::NeedGrant` with no
    /// grant: the kernel's to act on, a handler passes it up.
    pub async fn rest(&self, component: &'static str, req: Rest<'_>) -> Result<Reply, Refusal> {
        let token = self.grant().token().await?;
        let r = self
            .outside
            .call(
                component,
                req.path,
                req.query,
                Req {
                    method: Some(req.method),
                    json: req.json,
                    bearer: Some(&token),
                    headers: &[("Accept", "application/json")],
                    ..Req::default()
                },
            )
            .await?;
        let said = |template| {
            Refusal::Outside(Words::fill(
                template,
                vec![Slot::Words(Words::new(component))],
            ))
        };
        // A grant the service won't take is usually the client's
        // project: the words say where the fix is told.
        let check = |template| {
            Refusal::Outside(self.kernel().grant_refused(
                self.feature(),
                Words::fill(template, vec![Slot::Words(Words::new(component))]),
            ))
        };
        match r.status {
            401 => {
                self.kernel().grant_stale(self.feature(), self.owner);
                Err(check(NO_ACCESS))
            }
            403 => Err(check(FORBIDDEN)),
            429 => Err(said(BUSY)),
            500..=599 => Err(said(FAILED)),
            _ => Ok(r),
        }
    }
}
